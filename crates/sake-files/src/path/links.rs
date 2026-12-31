//! 名前の付け外し (リンク・削除・改名) と、今の場所。

use crate::notice::{Change, Entry};
use std::borrow::Cow;

use crate::{Answer, Case, Failure, Files, Manner, Names, Refusal};
use crate::name::whole;
use crate::open::{place, stored};
use crate::store::Store;
use crate::tree::{Body, End, Found, Last, named, NewBody, NodeId, RIGHTS, WRITE};

use super::{From, Move, Path, Replace};

impl<S: Store> Files<S> {
    /// 名前の最後に `/` の無い、何も無い所。
    pub(super) fn vacant_name(&mut self, path: Path<'_>) -> Answer<Found> {
        let found = self.vacant(path)?;
        if found.slash { Err(Refusal::NoEntry.into()) } else { Ok(found) }
    }

    /// `to` を指すシンボリックリンクを作る。
    ///
    /// # 契約
    /// - 拒む: 在るか、置けなければ `Refusal`、確かめていない使い方なら `Failure::Unmeasured`
    /// - 後: `to` のバイト列をそのまま持つリンク @test(every_case_answers_as_macos_did)
    /// - 失敗: 変えうる self.tree — 内部の食い違いのときだけ @test(a_refused_call_changes_nothing)
    #[flux_rs::spec(fn(&mut Self, &[u8], Path) -> Result<(), Failure>)]
    pub fn make_link(&mut self, to: &[u8], path: Path<'_>) -> Answer<()> {
        let mode = match self.rules.manner {
            Manner::Xnu => RIGHTS & !self.own.mask,
            Manner::Linux => {
                whole(&self.rules, to)?;
                RIGHTS
            }
        };
        let found = self.vacant_name(path)?;
        self.tree.create(&self.rules, self.own.identity, found, NewBody::Link(to.into()), mode).map(|_| ())
    }

    /// シンボリックリンクの指す名前。
    ///
    /// # 契約
    /// - 拒む: 無ければ `Refusal::NoEntry`、リンクでなければ `Refusal::Invalid`
    /// - 後: 作ったときのバイト列 @test(every_case_answers_as_macos_did)
    /// - 失敗: 変えうる self.tree — Linux で、たどったリンクの読んだ時刻だけ @test(a_refused_call_changes_nothing)
    #[flux_rs::spec(fn(&mut Self, Path) -> Result<Cow<[u8]>, Failure>)]
    pub fn link_target(&mut self, path: Path<'_>) -> Answer<Cow<'_, [u8]>> {
        let id = self.existing(path, false)?;
        if self.rules.manner == Manner::Linux && matches!(self.tree.node(id)?.body, Body::Link(_)) {
            self.tree.accessed(id, self.rules.reading)?;
        }
        match &self.tree.node(id)?.body {
            Body::Link(to) => Ok(Cow::Borrowed(to)),
            Body::Magic(magic) => Ok(Cow::Owned(self.tree.pointed(*magic)?)),
            Body::File | Body::Directory(_) | Body::Device(_) | Body::Fifo | Body::Socket | Body::Told(..) | Body::Namespace(_) => Err(Refusal::Invalid.into()),
        }
    }

    /// 在るものに、もう一つの名前を付ける。`follow` なら、元の名前の最後のシンボリックリンクをたどる。
    ///
    /// # 契約
    /// - 拒む: 元が無いか、ディレクトリか、新しい名前が在るか、置けなければ `Refusal`
    /// - 後: 二つの名前が同じものを指す @test(every_case_answers_as_macos_did)
    /// - 失敗: 変えうる self.tree — 内部の食い違いのときだけ @test(a_refused_call_changes_nothing)
    pub fn link(&mut self, from: Path<'_>, follow: bool, to: Path<'_>) -> Answer<()> {
        let id = self.existing(from, follow)?;
        let found = match self.rules.manner {
            Manner::Xnu => {
                self.tree.linkable(id)?;
                let found = self.vacant_name(to)?;
                self.tree.permit(found.parent, self.own.identity, WRITE)?;
                found
            }
            Manner::Linux => {
                let found = self.vacant_name(to)?;
                if self.tree.is_shared(id)? != self.tree.is_shared(found.parent)? {
                    return Err(Refusal::CrossDevice.into());
                }
                self.tree.enterable(found.parent, self.own.identity)?;
                self.tree.linkable(id)?;
                found
            }
        };
        let name = named(found.last, Refusal::Exists)?;
        self.tree.name(found.parent, name.clone(), id)?;
        self.tree.tell_alone(id, Change::Attributes)?;
        self.tree.tell_entry(found.parent, &name, false, Entry::Created);
        Ok(())
    }

    /// 名前を消す。
    ///
    /// # 契約
    /// - 拒む: 無いか、ディレクトリか、消す権限が無ければ `Refusal`
    /// - 後: 名前は無い。他の名前も使うものも無ければ、内容も消える @test(every_case_answers_as_macos_did)
    /// - 失敗: 変えうる self.store, self.tree — 置き場所の失敗か、内部の食い違いのときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    pub fn unlink(&mut self, path: Path<'_>) -> Answer<()> {
        let (parent, name) = match self.rules.manner {
            Manner::Xnu => {
                let found = self.find(path, End::Keep)?;
                let id = found.node.ok_or(Failure::Refused(Refusal::NoEntry))?;
                let name = named(found.last, Refusal::NotPermitted)?;
                if self.tree.is_directory(id)? {
                    return Err(Refusal::NotPermitted.into());
                }
                self.tree.permit(found.parent, self.own.identity, WRITE)?;
                (found.parent, name)
            }
            Manner::Linux => self.unlinked_by_linux(path)?,
        };
        self.remove_entry(parent, &name)
    }

    /// 空のディレクトリを消す。
    ///
    /// # 契約
    /// - 拒む: 無いか、ディレクトリでないか、空でないか、消す権限が無ければ `Refusal`
    /// - 後: 名前は無い。使っているものがあれば、名前の無いまま残る @test(every_case_answers_as_macos_did)
    /// - 失敗: 変えうる self.store, self.tree — 置き場所の失敗か、内部の食い違いのときと、macOS で、空でないと断った時の読んだ印だけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    pub fn remove_directory(&mut self, path: Path<'_>) -> Answer<()> {
        let (parent, name) = match self.rules.manner {
            Manner::Xnu => {
                let found = self.find(path, End::Keep)?;
                let id = found.node.ok_or(Failure::Refused(Refusal::NoEntry))?;
                let empty = self.tree.directory(id)?.is_empty();
                if found.last == Last::Here {
                    return Err(Refusal::Invalid.into());
                }
                self.tree.permit(found.parent, self.own.identity, WRITE)?;
                // (`..` の指すディレクトリには、たどってきたディレクトリが入っている)
                match named(found.last, Refusal::NotEmpty) {
                    Ok(name) if empty => (found.parent, name),
                    Ok(_) | Err(_) => {
                        // (空かを調べるのに読んでいる)
                        self.tree.accessed(id, self.rules.reading)?;
                        return Err(Refusal::NotEmpty.into());
                    }
                }
            }
            Manner::Linux => self.removed_by_linux(path)?,
        };
        self.remove_entry(parent, &name)
    }

    /// 名前のファイルの長さを変える。
    ///
    /// # 契約
    /// - 拒む: 負の長さなら `Refusal::Invalid`、無いか、ディレクトリか、書く権限が無ければ `Refusal`
    /// - 後: 長さは `size` で、伸びた所は 0 @test(every_case_answers_as_macos_did) @test(resizing_to_the_same_length_matches_linux)
    /// - 失敗: 変えうる self.store, self.tree — 置き場所の失敗のときと、Linux で、たどったリンクの読んだ時刻だけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    /// - 順序: 負の長さを、名前より先に断る @test(every_case_answers_as_macos_did)
    #[flux_rs::spec(fn(&mut Self, Path, i64) -> Result<(), Failure>)]
    pub fn resize(&mut self, path: Path<'_>, size: i64) -> Answer<()> {
        let size = place(size)?;
        let reached = self.reach(path, true)?;
        let id = reached.node;
        if self.tree.is_directory(id)? {
            return Err(Refusal::IsDirectory.into());
        }
        self.tree.permit(id, self.own.identity, WRITE)?;
        self.idle(id)?;
        // (Linux の tmpfs は、名前で呼ばれて長さが同じなら、捨てる内容を置いていなければ時刻を残さない)
        let kept = self.store.size(id.get()).map_err(stored)? == size && self.store.held(id.get()).map_err(stored)? == 0;
        if self.rules.manner == Manner::Linux && kept {
            self.disown(id)?;
            self.tree.tell(&reached, Change::Modified)
        } else {
            self.within_growth(id, size)?;
            self.cut(&reached, size)
        }
    }

    /// 名前を変える。
    ///
    /// # 契約
    /// - 拒む: 元が無いか、種類が合わないか、自分の下へ動かすか、置き換えるディレクトリが空でないか、権限が無ければ `Refusal`
    /// - 後: 元の名前は無く、行き先の名前が同じものを指す。二つが同じものなら何も変えない @test(every_case_answers_as_macos_did)
    /// - 失敗: 変えうる self.store, self.tree — 置き場所の失敗か、内部の食い違いのときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    /// - 順序: 確かめる順は OS の通り @test(every_case_answers_as_macos_did)
    pub fn rename(&mut self, from: Path<'_>, to: Path<'_>, replace: Replace) -> Answer<()> {
        let planned = match (self.rules.manner, replace) {
            (Manner::Xnu, Replace::Over) => self.moved_by_xnu(from, to)?,
            (Manner::Xnu, Replace::Never) => return Err(Failure::Unmeasured(Case::KeepingRename)),
            (Manner::Linux, _) => self.moved_by_linux(from, to, replace)?,
        };
        let Some(Move { from, to, over, directory }) = planned else { return Ok(()) };
        self.replaceable(directory, over)?;
        // (Linux は、置き換えた名前の位置を引き継ぐ)
        let place = self.tree.directory(to.0)?.place(&to.1);
        self.moved(Move { from, to, over, directory }, place)
    }

    /// 付け替えて知らせる。置き換えるものは、知らせ終わるまで放さない (消えた知らせは、名前の知らせの後に届く)。
    fn moved(&mut self, Move { from, to, over, directory }: Move, place: Option<i64>) -> Answer<()> {
        let id = self.tree.directory(from.0)?.entry(&from.1).ok_or(Failure::Broken("付け替える名前が無い"))?;
        if let Some(over) = over {
            self.tree.hold(over);
            let freed = self.tree.unname(to.0, &to.1, self.rules.reading)?;
            self.discard(freed)?;
        }
        let target = (to.0, to.1.clone());
        self.tree.rename((from.0, &from.1), to, place)?;
        let cookie = self.tree.cookie();
        self.tree.tell_entry(from.0, &from.1, directory, Entry::MovedFrom { cookie });
        self.tree.tell_entry(target.0, &target.1, directory, Entry::MovedTo { cookie });
        if let Some(over) = over {
            self.tree.tell_alone(over, Change::Attributes)?;
        }
        self.tree.tell_alone(id, Change::Moved)?;
        let Some(over) = over else { return Ok(()) };
        let freed = self.tree.release(over)?;
        self.discard(freed)
    }

    /// ディレクトリで置き換えるディレクトリが、空か。
    pub(super) fn replaceable(&self, directory: bool, over: Option<NodeId>) -> Answer<()> {
        match over {
            Some(over) if directory && !self.tree.directory(over)?.is_empty() => Err(Refusal::NotEmpty.into()),
            Some(_) | None => Ok(()),
        }
    }

    /// macOS の確かめ方での、名前の付け替え。
    pub(super) fn moved_by_xnu(&mut self, from: Path<'_>, to: Path<'_>) -> Answer<Option<Move>> {
        let source = self.find(from, End::Keep)?;
        let id = source.node.ok_or(Failure::Refused(Refusal::NoEntry))?;
        let target = self.find(to, End::Keep)?;
        let directory = self.tree.is_directory(id)?;
        let old = named(source.last, Refusal::Invalid)?;
        let new = named(target.last, Refusal::Invalid)?;
        if target.node.is_none() && (target.slash && !directory || self.tree.is_nameless(target.parent)?) {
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
        self.tree.permit(source.parent, self.own.identity, WRITE)?;
        if into != source.parent {
            if directory {
                // (`..` が変わる)
                self.tree.permit(id, self.own.identity, WRITE)?;
            }
            self.tree.permit(into, self.own.identity, WRITE)?;
        }
        if directory && self.tree.within(target.parent, id)? {
            return Err(Refusal::Invalid.into());
        }
        // 同じものの名前どうしなら何もしない。ただし、大文字と小文字だけが違う綴りに変えるなら、綴りを変える。
        let respelled = source.parent == target.parent && old == new && old.spelled() != new.spelled();
        if target.node == Some(id) && !respelled {
            return Ok(None);
        }
        Ok(Some(Move { directory, from: (source.parent, old), to: (target.parent, new), over: target.node.filter(|_| !respelled) }))
    }

    /// 根から今のディレクトリまでの名前。`/` で始まる。
    ///
    /// # 契約
    /// - 拒む: 消されたディレクトリなら `Refusal::NoEntry`、名前を元の字のまま覚えていない置き場所なら `Failure::Unmeasured`
    /// - 後: 根からたどると今のディレクトリに着く @test(files_match_linux)
    pub fn current(&self) -> Answer<Vec<u8>> {
        match self.rules.names {
            Names::Exact => self.tree.path(self.tree.current()?),
            Names::FoldCase => Err(Failure::Unmeasured(Case::NameBytes)),
        }
    }

    /// 開いてあるディレクトリを、今のディレクトリにする。
    ///
    /// # 契約
    /// - 拒む: 開いていないか、ディレクトリでないか、たどる権限が無ければ `Refusal`
    /// - 後: 今のディレクトリは記述子の指すもの @test(a_directory_is_entered_through_its_descriptor)
    /// - 失敗: 変えうる self.tree.places, self.store, self.tree — 置き場所の失敗か、内部の食い違いのときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    #[flux_rs::spec(fn(&mut Self, i32) -> Result<(), Failure>)]
    pub fn enter_open(&mut self, fd: i32) -> Answer<()> {
        self.enter(Path { from: From::Open(fd), name: b"." })
    }
}
