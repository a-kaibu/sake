//! メモリへ写したファイルを引いた名前の覚え。

use super::{NodeId, Tree};
use crate::program::Program;
use crate::{Answer, Failure};

impl Tree {
    /// `reference` を覚えて、その番号を返す。同じ引き方を覚えていれば、前の番号。
    pub(crate) fn keep_mapped(&mut self, reference: &Program) -> Answer<u32> {
        if !self.mapped.contains(reference) {
            self.hold(reference.node);
            self.hold(reference.parent);
            self.mapped.push(reference.clone());
            if !self.changes.contains_key(&reference.node) {
                self.changes.insert(reference.node, 0);
            }
        }
        let number = self.mapped.iter().position(|kept| kept == reference).ok_or(Failure::Broken("覚えた写したファイルが無い"))?;
        u32::try_from(number).map_err(|_| Failure::Broken("写したファイルが多すぎる"))
    }

    /// 覚えた番号 `file` のファイルと、その今の名前。
    pub(crate) fn mapped_name(&self, file: u32) -> Answer<(NodeId, Vec<u8>)> {
        let number = usize::try_from(file).map_err(|_| Failure::Broken("写したファイルの番号が大きすぎる"))?;
        let reference = self.mapped.get(number).ok_or(Failure::Broken("覚えの無いファイル"))?;
        Ok((reference.node, self.reference_path(reference)?))
    }

    /// 覚えた番号 `file` のファイルと、覚えた後に内容を変えた回数。
    pub(crate) fn mapped_changes(&self, file: u32) -> Answer<(NodeId, u64)> {
        let number = usize::try_from(file).map_err(|_| Failure::Broken("写したファイルの番号が大きすぎる"))?;
        let node = self.mapped.get(number).ok_or(Failure::Broken("覚えの無いファイル"))?.node;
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

    /// 覚えた名前の使っているもの。
    pub(crate) fn mapped_holds(&self) -> Vec<NodeId> {
        self.mapped.iter().flat_map(Program::uses).collect()
    }
}
