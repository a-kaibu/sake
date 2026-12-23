//! 名前への操作のうち、Linux が確かめる順 (fs/namei.c の、最後の区切りをたどらない操作)。

use crate::name::Name;
use crate::path::{Move, Replace};
use crate::store::Store;
use crate::tree::{End, Last, NodeId, WRITE};
use crate::{Answer, Case, Failure, Files, Path, Refusal};

/// 最後の区切りの名前。名前でなければ `other` で断る。長すぎる名前の理由は、その名前を探すときまで取っておく (内側の答え)。
///
/// # 契約
/// - 拒む: `.`・`..`・根なら `other`
/// - 後: 名前か、長すぎる名前を探したときの理由
fn plain(last: Last, other: Refusal) -> Answer<Answer<Name>> {
    match last {
        Last::Named(name) => Ok(Ok(name)),
        Last::Long(refusal) => Ok(Err(refusal.into())),
        Last::Here | Last::Up | Last::Root => Err(other.into()),
        Last::Program => Err(Failure::Unmeasured(Case::Processes)),
    }
}

impl<S: Store> Files<S> {
    /// 名前の親のディレクトリまでたどれるか (二つの名前を受け取る操作が、二つ目の名前を読む前に確かめること)。
    ///
    /// # 契約
    /// - 拒む: 親のディレクトリが無いか、たどれなければ `Refusal`
    /// - 後: たどれれば `()`。最後の名前が在るかは問わない @test(files_match_linux)
    /// - 変える: self.tree
    /// - 失敗: 変えうる self.tree — Linux で、たどったリンクの読んだ時刻だけ @test(a_refused_call_changes_nothing)
    pub fn reaches(&mut self, path: Path<'_>) -> Answer<()> {
        self.find(path, End::Parent).map(|_| ())
    }

    /// `unlink` の外す名前。
    ///
    /// # 契約
    /// - 拒む: 無いか、ディレクトリか、名前でないか、後ろに `/` があるか、消す権限が無ければ `Refusal`
    /// - 後: ディレクトリと、その中の名前
    /// - 変える: self.tree
    /// - 失敗: 変えうる self.tree — Linux で、たどったリンクの読んだ時刻だけ
    /// - 順序: 名前か、在るか、後ろの `/`、権限、種類の順に確かめる
    pub(crate) fn unlinked_by_linux(&mut self, path: Path<'_>) -> Answer<(NodeId, Name)> {
        let found = self.find(path, End::Parent)?;
        let name = plain(found.last, Refusal::IsDirectory)??;
        let id = found.node.ok_or(Failure::Refused(Refusal::NoEntry))?;
        let directory = self.tree.is_directory(id)?;
        if found.slash {
            return Err(if directory { Refusal::IsDirectory } else { Refusal::NotDirectory }.into());
        }
        self.tree.removable(found.parent, id, self.identity)?;
        if directory { Err(Refusal::IsDirectory.into()) } else { Ok((found.parent, name)) }
    }

    /// `rmdir` の外す名前。
    ///
    /// # 契約
    /// - 拒む: 無いか、ディレクトリでないか、名前でないか、空でないか、消す権限が無ければ `Refusal`
    /// - 後: ディレクトリと、その中の、空のディレクトリの名前
    /// - 変える: self.tree
    /// - 失敗: 変えうる self.tree — Linux で、たどったリンクの読んだ時刻だけ
    /// - 順序: 名前か、在るか、権限、種類、空かの順に確かめる
    pub(crate) fn removed_by_linux(&mut self, path: Path<'_>) -> Answer<(NodeId, Name)> {
        let found = self.find(path, End::Parent)?;
        let name = match found.last {
            Last::Named(name) => name,
            Last::Here => return Err(Refusal::Invalid.into()),
            Last::Up => return Err(Refusal::NotEmpty.into()),
            Last::Root => return Err(Refusal::Busy.into()),
            Last::Long(refusal) => return Err(refusal.into()),
            Last::Program => return Err(Failure::Unmeasured(Case::Processes)),
        };
        let id = found.node.ok_or(Failure::Refused(Refusal::NoEntry))?;
        self.tree.removable(found.parent, id, self.identity)?;
        if self.tree.directory(id)?.is_empty() { Ok((found.parent, name)) } else { Err(Refusal::NotEmpty.into()) }
    }

    /// `rename` の付け替え。
    ///
    /// # 契約
    /// - 拒む: 元が無いか、名前でないか、種類が合わないか、自分の下へ動かすか、置き換えるディレクトリが空でないか、権限が無ければ `Refusal`
    /// - 後: 外す名前と付ける名前。二つが同じものなら `None`
    /// - 変える: self.tree
    /// - 失敗: 変えうる self.tree — Linux で、たどったリンクの読んだ時刻だけ
    /// - 順序: 名前か、在るか、後ろの `/`、上下、権限、種類、空かの順に確かめる
    pub(crate) fn moved_by_linux(&mut self, from: Path<'_>, to: Path<'_>, replace: Replace) -> Answer<Option<Move>> {
        let source = self.find(from, End::Parent)?;
        let target = self.find(to, End::Parent)?;
        let old = plain(source.last, Refusal::Busy)?;
        let new = plain(target.last, match replace {
            Replace::Over => Refusal::Busy,
            Replace::Never => Refusal::Exists,
        })?;
        let old = old?;
        let id = source.node.ok_or(Failure::Refused(Refusal::NoEntry))?;
        let new = new?;
        if replace == Replace::Never && target.node.is_some() {
            return Err(Refusal::Exists.into());
        }
        let directory = self.tree.is_directory(id)?;
        if !directory && (source.slash || target.slash) {
            return Err(Refusal::NotDirectory.into());
        }
        if directory && self.tree.within(target.parent, id)? {
            return Err(Refusal::Invalid.into());
        }
        if let Some(over) = target.node
            && self.tree.is_directory(over)?
            && source.parent != target.parent
            && self.tree.within(source.parent, over)?
        {
            return Err(Refusal::NotEmpty.into());
        }
        if target.node == Some(id) {
            return Ok(None);
        }
        self.tree.removable(source.parent, id, self.identity)?;
        match target.node {
            None => self.tree.enterable(target.parent, self.identity)?,
            Some(over) => {
                self.tree.removable(target.parent, over, self.identity)?;
                match (directory, self.tree.is_directory(over)?) {
                    (true, false) => return Err(Refusal::NotDirectory.into()),
                    (false, true) => return Err(Refusal::IsDirectory.into()),
                    (true, true) | (false, false) => {}
                }
            }
        }
        if directory && source.parent != target.parent {
            // (`..` が変わる)
            self.tree.permit(id, self.identity, WRITE)?;
        }
        Ok(Some(Move { directory, from: (source.parent, old), to: (target.parent, new), over: target.node }))
    }
}
