//! 内部の表が互いに合っているかを確かめる。

use crate::store::Store;
use crate::tree::NodeId;
use crate::{Answer, Files};

impl<S: Store> Files<S> {
    /// 内部の表が互いに合っているかを確かめる。
    ///
    /// # 契約
    /// - 拒む: 合わない所があれば `Failure::Broken`
    /// - 後: 名前の数、使われている数、親、木のつながり、記述子の数が全て合っている @test(every_case_answers_as_macos_did)
    pub fn audit(&self) -> Answer<()> {
        let mut holds = self.users()?;
        holds.extend(self.store.watched());
        holds.extend(self.tree.namespace_nodes());
        self.tree.audit(&holds)
    }

    /// プロセスと開いたものの使っている節の全て。
    pub(crate) fn users(&self) -> Answer<Vec<NodeId>> {
        let mut descriptors = Vec::new();
        let mut holds: Vec<NodeId> = self.tree.places().iter().map(|spot| spot.node).collect();
        for (_, parked) in self.others.values() {
            descriptors.push(parked);
        }
        holds.extend(self.table.audit(&descriptors)?);
        holds.extend(self.tree.running());
        holds.extend(self.tree.named_openings());
        Ok(holds)
    }
}
