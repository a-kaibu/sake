//! メモリへ写したファイルの内容の版と、名前。

use super::{NodeId, Tree};
use crate::{Answer, Failure};

impl Tree {
    /// `id` の内容を変えた回数を、これから数える。
    pub(crate) fn count_changes(&mut self, id: NodeId) {
        self.changes.entry(id).or_insert(0);
    }

    /// 開いたもの `description` を引いたファイルと、その今の名前。
    pub(crate) fn mapped_name(&self, description: u64) -> Answer<(NodeId, Vec<u8>)> {
        let reference = self.opening(description).ok_or(Failure::Broken("覚えの無いファイル"))?;
        Ok((reference.node, self.reference_path(reference)?))
    }

    /// 開いたもの `description` のファイルと、覚えた後に内容を変えた回数。
    pub(crate) fn mapped_changes(&self, description: u64) -> Answer<(NodeId, u64)> {
        let node = self.opening(description).ok_or(Failure::Broken("覚えの無いファイル"))?.node;
        let count = *self.changes.get(&node).ok_or(Failure::Broken("写したファイルの版が無い"))?;
        Ok((node, count))
    }

    /// 内容を変えたことを残す。
    pub(super) fn written(&mut self, id: NodeId) -> Answer<()> {
        self.look(id)?;
        let now = self.now;
        let node = self.nodes.get_mut(&id).ok_or(Failure::Broken("番号のものが木に無い"))?;
        node.times.note_write(now);
        if let Some(count) = self.changes.get_mut(&id) {
            *count = count.wrapping_add(1);
        }
        Ok(())
    }

    /// 知らせない書き込みの時刻を残す。Linux は、パイプの読み書きと、何も書かなかった書き込みを見張りに知らせない。
    pub(crate) fn stamp_written(&mut self, id: NodeId) -> Answer<()> {
        self.written(id)
    }

}
