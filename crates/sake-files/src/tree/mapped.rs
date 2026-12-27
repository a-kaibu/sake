//! メモリへ写したファイルを引いた名前の覚え。

use super::{NodeId, Tree};
use crate::program::Program;
use crate::{Answer, Failure};

impl Tree {
    /// `reference` を覚えて、その番号を返す。同じ引き方を覚えていれば、前の番号。
    pub(crate) fn keep_mapped(&mut self, reference: &Program) -> Answer<u32> {
        let found = self.mapped.iter().position(|kept| kept == reference);
        let number = match found {
            Some(number) => number,
            None => {
                self.hold(reference.node);
                self.hold(reference.parent);
                self.mapped.push(reference.clone());
                self.mapped.len().saturating_sub(1)
            }
        };
        u32::try_from(number).map_err(|_| Failure::Broken("写したファイルが多すぎる"))
    }

    /// 覚えた番号 `file` のファイルと、その今の名前。
    pub(crate) fn mapped_name(&self, file: u32) -> Answer<(NodeId, Vec<u8>)> {
        let number = usize::try_from(file).map_err(|_| Failure::Broken("写したファイルの番号が大きすぎる"))?;
        let reference = self.mapped.get(number).ok_or(Failure::Broken("覚えの無いファイル"))?;
        Ok((reference.node, self.reference_path(reference)?))
    }

    /// 覚えた名前の使っているもの。
    pub(crate) fn mapped_holds(&self) -> Vec<NodeId> {
        self.mapped.iter().flat_map(Program::uses).collect()
    }
}
