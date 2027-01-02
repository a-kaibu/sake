//! メモリへ写したファイルの名前と、書き込みの時刻。

use super::{NodeId, Tree};
use crate::{Answer, Failure};

impl Tree {
    /// 開いたもの `description` を引いたファイルと、その今の名前。
    pub(crate) fn mapped_name(&self, description: u64) -> Answer<(NodeId, Vec<u8>)> {
        let reference = self.opening(description).ok_or(Failure::Broken("覚えの無いファイル"))?;
        Ok((reference.node.node, self.reference_path(reference)?))
    }

    /// 内容を変えたことを残す。
    pub(super) fn written(&mut self, id: NodeId) -> Answer<()> {
        self.look(id)?;
        let now = self.now;
        let node = self.nodes.get_mut(&id).ok_or(Failure::Broken("番号のものが木に無い"))?;
        node.times.note_write(now);
        Ok(())
    }

    /// 知らせない書き込みの時刻を残す。Linux は、パイプの読み書きと、何も書かなかった書き込みを見張りに知らせない。
    pub(crate) fn stamp_written(&mut self, id: NodeId) -> Answer<()> {
        self.written(id)
    }
}
