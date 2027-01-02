//! 記述子一つの指すもの。

use super::Target;
use crate::tree::NodeId;
use sake_num::{Absent, OrAbsent as _};

use super::{Description, Descriptors, Table};
use crate::{Answer, Failure};

impl Table {
    /// `held` の表 (無ければ今のプロセスの表) の記述子 `fd` の、開いたものと、その番号と、exec で閉じる印。開いていなければ `None`。
    pub(crate) fn entry(&self, held: Option<&Descriptors>, fd: i32) -> Answer<Option<(Description, u64, bool)>> {
        let held = held.absent(Absent::Omitted, &self.descriptors);
        let Some(descriptor) = held.0.get(&fd) else { return Ok(None) };
        let description = self.descriptions.get(&descriptor.description).copied().ok_or(Failure::Broken("記述子の指すものが無い"))?;
        Ok(Some((description, descriptor.description, descriptor.close_on_exec)))
    }

    /// 書く向きに開いた、木の中のものの全て。(開いたものの番号, 節)。
    pub(crate) fn written(&self) -> impl Iterator<Item = (u64, NodeId)> {
        self.descriptions.iter().filter_map(|(&description, held)| match held.target {
            Target::Node(node) if held.opened.access.writes() => Some((description, node)),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Outside(_) | Target::Socket(_) | Target::Inet(_) | Target::Route(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) | Target::Terminal { .. } => None,
        })
    }
}
