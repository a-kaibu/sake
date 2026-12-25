//! 名前への操作。

use crate::open::{place, stored};
use crate::store::Store;
use crate::table::Target;
use crate::tree::{Body, Found, Last, NewBody, NodeId, RIGHTS, SEARCH, Stat, WRITE, named};
use crate::{Answer, Case, Failure, Files, Refusal};

/// 名前をたどり始める所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum From {
    /// 今のディレクトリ。
    Current,
    /// 開いてあるディレクトリの記述子 (`openat` など)。
    Open(i32),
}

/// 名前と、たどり始める所。`/` で始まる名前は、いつも根から。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Path<'a> {
    /// たどり始める所。
    pub from: From,
    /// 名前。
    pub name: &'a [u8],
}

impl<'a> Path<'a> {
    /// 今のディレクトリからの名前。
    ///
    /// # 契約
    /// - 後: 今のディレクトリから `name` をたどる @test(every_case_answers_as_macos_did)
    ///
    /// 篩型で絞らない: 名前はどの長さでも
    #[must_use]
    #[flux_rs::spec(fn(&[u8]) -> Path)]
    pub const fn here(name: &'a [u8]) -> Path<'a> {
        Path { from: From::Current, name }
    }
}

impl<S: Store> Files<S> {
    /// 名前をたどる。
    ///
    /// # 契約
    /// - 拒む: 始める所がディレクトリでないか、たどれなければ `Refusal`、確かめていない使い方なら `Failure::Unmeasured`
    /// - 後: 最後の区切りと、その指すもの
    pub(crate) fn find(&self, path: Path<'_>, follow: bool) -> Answer<Found> {
        let start = match path.from {
            From::Open(fd) if !path.name.starts_with(b"/") => match self.table.description(fd)?.target {
                Target::Node(id) => id,
                Target::PipeRead(_) | Target::PipeWrite(_) | Target::Outside(_) => return Err(Refusal::NotDirectory.into()),
            },
            From::Current | From::Open(_) => self.current,
        };
        self.tree.find(&self.rules, self.identity, start, path.name, follow)
    }

    /// 名前の指す、在るもの。
    ///
    /// # 契約
    /// - 拒む: 無ければ `Refusal::NoEntry`、たどれなければ `Failure`
    /// - 後: 在るものの番号
    fn existing(&self, path: Path<'_>, follow: bool) -> Answer<NodeId> {
        self.find(path, follow)?.node.ok_or(Failure::Refused(Refusal::NoEntry))
    }

    /// 新しいものを置ける、何も無い所。
    ///
    /// # 契約
    /// - 拒む: 在れば `Refusal::Exists`、根そのものなら確かめていない使い方として止める
    /// - 後: 何も無い所
    fn vacant(&self, path: Path<'_>) -> Answer<Found> {
        let found = self.find(path, false)?;
        match (&found.last, found.node) {
            (Last::Root, _) => Err(Failure::Unmeasured(Case::Root)),
            (_, Some(_)) => Err(Refusal::Exists.into()),
            (_, None) => Ok(found),
        }
    }

    /// 名前のものの `stat`。
    ///
    /// # 契約
    /// - 拒む: 無いか、たどれなければ `Failure`
    /// - 後: 種類・権限・リンク数・持ち主・大きさ。`follow` でなければ、最後のシンボリックリンクそのもの @test(every_case_answers_as_macos_did)
    pub fn stat(&self, path: Path<'_>, follow: bool) -> Answer<Stat> {
        self.show(self.existing(path, follow)?)
    }

    /// 名前のものに `want` の全てをしてよいか。ビットは 4 が読み、2 が書き、1 が実行。
    ///
    /// # 契約
    /// - 拒む: 無いか、たどれないか、権限が無ければ `Refusal`
    /// - 後: してよい @test(every_case_answers_as_macos_did)
    ///
    /// 篩型で絞らない: 権限はどの値でも
    #[flux_rs::spec(fn(&Self, Path, u16) -> Result<(), Failure>)]
    pub fn may(&self, path: Path<'_>, want: u16) -> Answer<()> {
        self.tree.permit(self.existing(path, true)?, self.identity, want)
    }

    /// 今のディレクトリを変える。
    ///
    /// # 契約
    /// - 拒む: 無いか、ディレクトリでないか、たどる権限が無ければ `Refusal`
    /// - 後: 今のディレクトリは名前の指すもの @test(every_case_answers_as_macos_did)
    /// - 変える: self.current, self.store, self.tree
    /// - 失敗: 変えうる self.current, self.store, self.tree — 置き場所の失敗か、内部の食い違いのときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    pub fn enter(&mut self, path: Path<'_>) -> Answer<()> {
        let id = self.existing(path, true)?;
        self.tree.directory(id)?;
        self.tree.permit(id, self.identity, SEARCH)?;
        self.tree.hold(id);
        let before = std::mem::replace(&mut self.current, id);
        let freed = self.tree.release(before)?;
        self.discard(freed)
    }

    /// 権限を変える。
    ///
    /// # 契約
    /// - 拒む: 無いか、持ち主でないか、属さないグループのものに set-group-ID を頼めば `Refusal`
    /// - 後: 権限は `mode` の下の 12 ビット @test(every_case_answers_as_macos_did)
    /// - 変える: self.tree
    /// - 失敗: 何も変えない @test(a_refused_call_changes_nothing)
    ///
    /// 篩型で絞らない: 権限はどの値でも (下の 12 ビットだけを使う)
    #[flux_rs::spec(fn(&mut Self, Path, u16) -> Result<(), Failure>)]
    pub fn set_mode(&mut self, path: Path<'_>, mode: u16) -> Answer<()> {
        let id = self.existing(path, true)?;
        let owner = self.tree.node(id)?.owner;
        if self.identity.user == 0 {
            return Err(Failure::Unmeasured(Case::Superuser));
        }
        if owner.user != self.identity.user || (mode & 0o2000 != 0 && owner.group != self.identity.group) {
            return Err(Refusal::NotPermitted.into());
        }
        self.tree.set_mode(id, mode & 0o7777)
    }

    /// ディレクトリを作る。
    ///
    /// # 契約
    /// - 拒む: 在るか、置けなければ `Refusal`、確かめていない使い方なら `Failure::Unmeasured`
    /// - 後: 空のディレクトリ。権限は `mode` から umask を外したもの @test(every_case_answers_as_macos_did)
    /// - 変える: self.tree
    /// - 失敗: 変えうる self.tree — 内部の食い違いのときだけ @test(a_refused_call_changes_nothing)
    ///
    /// 篩型で絞らない: 権限はどの値でも (下の 9 ビットだけを使う)
    #[flux_rs::spec(fn(&mut Self, Path, u16) -> Result<(), Failure>)]
    pub fn make_directory(&mut self, path: Path<'_>, mode: u16) -> Answer<()> {
        let found = self.vacant(path)?;
        self.tree.create(&self.rules, self.identity, found, NewBody::Directory, mode & RIGHTS & !self.mask).map(|_| ())
    }

    /// 名前の最後に `/` の無い、何も無い所。
    ///
    /// # 契約
    /// - 拒む: 在れば `Refusal::Exists`、`/` で終われば `Refusal::NoEntry`
    /// - 後: 何も無い所
    fn vacant_name(&self, path: Path<'_>) -> Answer<Found> {
        let found = self.vacant(path)?;
        if found.slash { Err(Refusal::NoEntry.into()) } else { Ok(found) }
    }

    /// `to` を指すシンボリックリンクを作る。
    ///
    /// # 契約
    /// - 拒む: 在るか、置けなければ `Refusal`、確かめていない使い方なら `Failure::Unmeasured`
    /// - 後: `to` のバイト列をそのまま持つリンク @test(every_case_answers_as_macos_did)
    /// - 変える: self.tree
    /// - 失敗: 変えうる self.tree — 内部の食い違いのときだけ @test(a_refused_call_changes_nothing)
    ///
    /// 篩型で絞らない: 名前はどの長さでも
    #[flux_rs::spec(fn(&mut Self, &[u8], Path) -> Result<(), Failure>)]
    pub fn make_link(&mut self, to: &[u8], path: Path<'_>) -> Answer<()> {
        let found = self.vacant_name(path)?;
        self.tree.create(&self.rules, self.identity, found, NewBody::Link(to.into()), RIGHTS & !self.mask).map(|_| ())
    }

    /// シンボリックリンクの指す名前。
    ///
    /// # 契約
    /// - 拒む: 無ければ `Refusal::NoEntry`、リンクでなければ `Refusal::Invalid`
    /// - 後: 作ったときのバイト列 @test(every_case_answers_as_macos_did)
    ///
    /// 篩型で絞らない: 名前はどれでも (無ければ断る)
    #[flux_rs::spec(fn(&Self, Path) -> Result<&[u8], Failure>)]
    pub fn link_target(&self, path: Path<'_>) -> Answer<&[u8]> {
        match &self.tree.node(self.existing(path, false)?)?.body {
            Body::Link(to) => Ok(to),
            Body::File | Body::Directory(_) => Err(Refusal::Invalid.into()),
        }
    }

    /// 在るものに、もう一つの名前を付ける。`follow` なら、元の名前の最後のシンボリックリンクをたどる。
    ///
    /// # 契約
    /// - 拒む: 元が無いか、ディレクトリか、新しい名前が在るか、置けなければ `Refusal`
    /// - 後: 二つの名前が同じものを指す @test(every_case_answers_as_macos_did)
    /// - 変える: self.tree
    /// - 失敗: 変えうる self.tree — 内部の食い違いのときだけ @test(a_refused_call_changes_nothing)
    pub fn link(&mut self, from: Path<'_>, follow: bool, to: Path<'_>) -> Answer<()> {
        let id = self.existing(from, follow)?;
        if self.tree.is_directory(id)? {
            return Err(Refusal::NotPermitted.into());
        }
        let found = self.vacant_name(to)?;
        self.tree.permit(found.parent, self.identity, WRITE)?;
        self.tree.name(found.parent, named(found.last, Refusal::Exists)?, id)
    }

    /// 名前を消す。
    ///
    /// # 契約
    /// - 拒む: 無いか、ディレクトリか、消す権限が無ければ `Refusal`
    /// - 後: 名前は無い。他の名前も使うものも無ければ、内容も消える @test(every_case_answers_as_macos_did)
    /// - 変える: self.store, self.tree
    /// - 失敗: 変えうる self.store, self.tree — 置き場所の失敗か、内部の食い違いのときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    pub fn unlink(&mut self, path: Path<'_>) -> Answer<()> {
        let found = self.find(path, false)?;
        let id = found.node.ok_or(Failure::Refused(Refusal::NoEntry))?;
        let name = named(found.last, Refusal::NotPermitted)?;
        if self.tree.is_directory(id)? {
            return Err(Refusal::NotPermitted.into());
        }
        self.tree.permit(found.parent, self.identity, WRITE)?;
        let freed = self.tree.unname(found.parent, &name)?;
        self.discard(freed)
    }

    /// 空のディレクトリを消す。
    ///
    /// # 契約
    /// - 拒む: 無いか、ディレクトリでないか、空でないか、消す権限が無ければ `Refusal`
    /// - 後: 名前は無い。使っているものがあれば、名前の無いまま残る @test(every_case_answers_as_macos_did)
    /// - 変える: self.store, self.tree
    /// - 失敗: 変えうる self.store, self.tree — 置き場所の失敗か、内部の食い違いのときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    pub fn remove_directory(&mut self, path: Path<'_>) -> Answer<()> {
        let found = self.find(path, false)?;
        let id = found.node.ok_or(Failure::Refused(Refusal::NoEntry))?;
        let empty = self.tree.directory(id)?.is_empty();
        if found.last == Last::Here {
            return Err(Refusal::Invalid.into());
        }
        self.tree.permit(found.parent, self.identity, WRITE)?;
        // (`..` の指すディレクトリには、たどってきたディレクトリが入っている)
        let name = named(found.last, Refusal::NotEmpty)?;
        if !empty {
            return Err(Refusal::NotEmpty.into());
        }
        let freed = self.tree.unname(found.parent, &name)?;
        self.discard(freed)
    }

    /// 名前のファイルの長さを変える。
    ///
    /// # 契約
    /// - 拒む: 負の長さなら `Refusal::Invalid`、無いか、ディレクトリか、書く権限が無ければ `Refusal`
    /// - 後: 長さは `size` で、伸びた所は 0 @test(every_case_answers_as_macos_did)
    /// - 変える: self.store
    /// - 失敗: 変えうる self.store — 置き場所の失敗のときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    /// - 順序: 負の長さを、名前より先に断る @test(every_case_answers_as_macos_did)
    ///
    /// 篩型で絞らない: 長さはどの値でも (負なら断る)
    #[flux_rs::spec(fn(&mut Self, Path, i64) -> Result<(), Failure>)]
    pub fn resize(&mut self, path: Path<'_>, size: i64) -> Answer<()> {
        let size = place(size)?;
        let id = self.existing(path, true)?;
        if self.tree.is_directory(id)? {
            return Err(Refusal::IsDirectory.into());
        }
        self.tree.permit(id, self.identity, WRITE)?;
        self.store.resize(id.get(), size).map_err(stored)
    }

    /// 名前を変える。行き先が在れば置き換える。
    ///
    /// # 契約
    /// - 拒む: 元が無いか、種類が合わないか、自分の下へ動かすか、置き換えるディレクトリが空でないか、権限が無ければ `Refusal`
    /// - 後: 元の名前は無く、行き先の名前が同じものを指す。二つが同じものなら何も変えない @test(every_case_answers_as_macos_did)
    /// - 変える: self.store, self.tree
    /// - 失敗: 変えうる self.store, self.tree — 置き場所の失敗か、内部の食い違いのときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    /// - 順序: 種類、すぐ上の二つのディレクトリ、権限、残りの上のディレクトリ、空かの順に確かめる @test(every_case_answers_as_macos_did)
    pub fn rename(&mut self, from: Path<'_>, to: Path<'_>) -> Answer<()> {
        let source = self.find(from, false)?;
        let id = source.node.ok_or(Failure::Refused(Refusal::NoEntry))?;
        let target = self.find(to, false)?;
        let directory = self.tree.is_directory(id)?;
        let old = named(source.last, Refusal::Invalid)?;
        let new = named(target.last, Refusal::Invalid)?;
        if target.node.is_none() && target.slash && !directory {
            return Err(Refusal::NoEntry.into());
        }
        // 置き換えるディレクトリは、入れるディレクトリの代わりに、それ自身の権限を問われる。
        let into = match target.node {
            Some(over) => match (directory, self.tree.is_directory(over)?) {
                (true, false) => return Err(Refusal::NotDirectory.into()),
                (false, true) => return Err(Refusal::IsDirectory.into()),
                (true, true) => over,
                (false, false) => target.parent,
            },
            None => target.parent,
        };
        if directory && (target.parent == id || self.tree.parent(target.parent)? == id) {
            return Err(Refusal::Invalid.into());
        }
        self.tree.permit(source.parent, self.identity, WRITE)?;
        if into != source.parent {
            if directory {
                // (`..` が変わる)
                self.tree.permit(id, self.identity, WRITE)?;
            }
            self.tree.permit(into, self.identity, WRITE)?;
        }
        if directory && self.tree.within(target.parent, id)? {
            return Err(Refusal::Invalid.into());
        }
        if target.node == Some(id) {
            return Ok(());
        }
        let freed = match target.node {
            Some(over) if directory && !self.tree.directory(over)?.is_empty() => return Err(Refusal::NotEmpty.into()),
            Some(_) => self.tree.unname(target.parent, &new)?,
            None => None,
        };
        self.tree.rename((source.parent, &old), (target.parent, new))?;
        self.discard(freed)
    }

    /// 開いてあるディレクトリを、今のディレクトリにする。
    ///
    /// # 契約
    /// - 拒む: 開いていないか、ディレクトリでないか、たどる権限が無ければ `Refusal`
    /// - 後: 今のディレクトリは記述子の指すもの @test(a_directory_is_entered_through_its_descriptor)
    /// - 変える: self.current, self.store, self.tree
    /// - 失敗: 変えうる self.current, self.store, self.tree — 置き場所の失敗か、内部の食い違いのときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    ///
    /// 篩型で絞らない: 番号はどの値でも (開いていなければ断る)
    #[flux_rs::spec(fn(&mut Self, i32) -> Result<(), Failure>)]
    pub fn enter_open(&mut self, fd: i32) -> Answer<()> {
        self.enter(Path { from: From::Open(fd), name: b"." })
    }
}
