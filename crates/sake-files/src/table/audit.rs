//! 開いたものの表が合っているかを確かめる。

use crate::{Answer, Failure};
use crate::tree::NodeId;

use super::{Descriptors, Table, Target};
impl Table {
    /// `others` の他のプロセスの記述子も合わせて、表が互いに合っているかを確かめ、木の中の使っているものを返す。
    pub(crate) fn audit(&self, others: &[&Descriptors]) -> Answer<Vec<NodeId>> {
        let mut nodes = Vec::new();
        let mut every = Vec::new();
        for descriptors in std::iter::once(&self.descriptors).chain(others.iter().copied()) {
            for (fd, descriptor) in &descriptors.0 {
                every.push((*fd, descriptor.description));
            }
        }
        for (id, description) in &self.descriptions {
            let holders = every.iter().filter(|used| used.1 == *id).count().saturating_add(self.mappings_of(*id)).saturating_add(self.pairs.in_flight(*id)).saturating_add(self.orphaned.iter().filter(|used| *used == id).count()).saturating_add(self.held.iter().filter(|used| *used == id).count());
            if holders == 0 || holders != description.holders || description.offset < 0 {
                return Err(Failure::Broken("開いたものの、記述子の数か位置"));
            }
            if let Target::Node(node) | Target::Fifo { node, .. } = description.target {
                nodes.push(node);
            }
        }
        for bound in self.bound.values() {
            nodes.extend(bound.node());
        }
        for (id, pipe) in &self.pipes {
            if (pipe.read, pipe.write) != self.sides(*id) || !(pipe.read || pipe.write) || !pipe.is_whole() {
                return Err(Failure::Broken("パイプの両側の開き方か、ページの分かれ方"));
            }
        }
        let known = every.iter().all(|used| self.is_number(used.0) && self.descriptions.contains_key(&used.1));
        if known { Ok(nodes) } else { Err(Failure::Broken("記述子の番号か、指すもの")) }
    }
}
