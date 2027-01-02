//! 名前への操作のうち、Linux が確かめる順 (fs/namei.c の、最後の区切りをたどらない操作)。

use crate::name::Name;
use crate::path::{Move, Replace};
use crate::store::Store;
use crate::tree::{End, Last, NodeId, WRITE};
use crate::volume::Mounted;
use crate::{Answer, Case, Failure, Files, Path, Refusal};

/// 最後の区切りの名前。名前でなければ `other` で断る。長すぎる名前の理由は、その名前を探すときまで取っておく (内側の答え)。
fn plain(last: Last, other: Refusal) -> Answer<Answer<Name>> {
    match last {
        Last::Named(name) => Ok(Ok(name)),
        Last::Long(refusal) => Ok(Err(refusal.into())),
        Last::Unusable => Err(Refusal::IllegalSequence.into()),
        Last::Here | Last::Up | Last::Root => Err(other.into()),
        Last::Program(_) | Last::Opened(_) => Err(Failure::Unmeasured(Case::Processes)),
    }
}

impl<S: Store> Files<S> {
    /// 名前の親のディレクトリまでたどれるか (二つの名前を受け取る操作が、二つ目の名前を読む前に確かめること)。
    ///
    /// # 契約
    /// - 拒む: 親のディレクトリが無いか、たどれなければ `Refusal`
    /// - 後: たどれれば `()`。最後の名前が在るかは問わない @test(files_match_linux)
    /// - 失敗: 変えうる self.tree — Linux で、たどったリンクの読んだ時刻だけ @test(a_refused_call_changes_nothing)
    pub fn reaches(&mut self, path: Path<'_>) -> Answer<()> {
        self.find(path, End::Parent).map(|_| ())
    }

    /// `unlink` の外す名前。
    pub(crate) fn unlinked_by_linux(&mut self, path: Path<'_>) -> Answer<(NodeId, Name)> {
        let found = self.find(path, End::Parent)?;
        let name = plain(found.last, Refusal::IsDirectory)??;
        self.tree.writable(found.parent.mount)?;
        let id = found.node.ok_or(Failure::Refused(Refusal::NoEntry))?;
        let directory = self.tree.is_directory(id.node)?;
        if found.slash {
            return Err(if directory { Refusal::IsDirectory } else { Refusal::NotDirectory }.into());
        }
        self.tree.removable(found.parent.node, id.node, self.own)?;
        if !directory && self.tree.is_mount_point(found.parent, id)? {
            return Err(Refusal::Busy.into());
        }
        if directory { Err(Refusal::IsDirectory.into()) } else { Ok((found.parent.node, name)) }
    }

    /// `rmdir` の外す名前。
    pub(crate) fn removed_by_linux(&mut self, path: Path<'_>) -> Answer<(NodeId, Name)> {
        let found = self.find(path, End::Parent)?;
        let name = match found.last {
            Last::Named(name) => name,
            Last::Here => return Err(Refusal::Invalid.into()),
            Last::Up => return Err(Refusal::NotEmpty.into()),
            Last::Root => return Err(Refusal::Busy.into()),
            Last::Long(refusal) => return Err(refusal.into()),
            Last::Unusable => return Err(Refusal::IllegalSequence.into()),
            Last::Program(_) | Last::Opened(_) => return Err(Failure::Unmeasured(Case::Processes)),
        };
        self.tree.writable(found.parent.mount)?;
        let id = found.node.ok_or(Failure::Refused(Refusal::NoEntry))?;
        self.tree.removable(found.parent.node, id.node, self.own)?;
        if self.tree.is_mount_point(found.parent, id)? {
            return Err(Refusal::Busy.into());
        }
        if self.tree.directory(id.node)?.is_empty() { Ok((found.parent.node, name)) } else { Err(Refusal::NotEmpty.into()) }
    }

    /// `rename` の付け替え。
    pub(crate) fn moved_by_linux(&mut self, from: Path<'_>, to: Path<'_>, replace: Replace) -> Answer<Option<Move>> {
        let source = self.find(from, End::Parent)?;
        let target = self.find(to, End::Parent)?;
        if source.parent.mount != target.parent.mount || Mounted::holding(self.tree.node(source.parent.node)?) != Mounted::holding(self.tree.node(target.parent.node)?) {
            return Err(Refusal::CrossDevice.into());
        }
        self.tree.writable(target.parent.mount)?;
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
        let directory = self.tree.is_directory(id.node)?;
        if !directory && (source.slash || target.slash) {
            return Err(Refusal::NotDirectory.into());
        }
        if directory && self.tree.descends(target.parent.node, id.node)? {
            return Err(Refusal::Invalid.into());
        }
        if let Some(over) = target.node
            && self.tree.is_directory(over.node)?
            && source.parent != target.parent
            && self.tree.descends(source.parent.node, over.node)?
        {
            return Err(Refusal::NotEmpty.into());
        }
        if target.node == Some(id) {
            return Ok(None);
        }
        self.tree.removable(source.parent.node, id.node, self.own)?;
        match target.node {
            None => self.tree.enterable(target.parent.node, self.own)?,
            Some(over) => {
                self.tree.removable(target.parent.node, over.node, self.own)?;
                match (directory, self.tree.is_directory(over.node)?) {
                    (true, false) => return Err(Refusal::NotDirectory.into()),
                    (false, true) => return Err(Refusal::IsDirectory.into()),
                    (true, true) | (false, false) => {}
                }
            }
        }
        if self.tree.is_mount_point(source.parent, id)? {
            return Err(Refusal::Busy.into());
        }
        if let Some(over) = target.node
            && self.tree.is_mount_point(target.parent, over)?
        {
            return Err(Refusal::Busy.into());
        }
        if directory && source.parent != target.parent {
            // (`..` が変わる)
            self.tree.permit(id.node, self.own, WRITE)?;
        }
        Ok(Some(Move { directory, from: (source.parent.node, old), to: (target.parent.node, new), over: target.node.map(|over| over.node) }))
    }
}
