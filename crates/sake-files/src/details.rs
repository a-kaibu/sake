//! 記述子一つの様子 (`/proc/<番号>/fdinfo/<記述子>` の元)。

use crate::processes::Process;
use crate::shown::Shown;
use crate::store::Store;
use crate::table::{Opened, Target};
use crate::volume::Mounted;
use crate::{Answer, Failure, Files};

/// 開いたものの、位置と旗と指す先。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Details {
    /// 次に読み書きする位置。
    pub offset: i64,
    /// 開いた向きと状態の旗。
    pub opened: Opened,
    /// exec で閉じる。
    pub close_on_exec: bool,
    /// 指す先の `fstat`。
    pub shown: Shown,
    /// 指す先を開いた繋ぎ。
    pub holder: Holder,
}

/// 開いたものの指す先を持つ繋ぎ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holder {
    /// `mountinfo` に出る繋ぎの番号。根の木は 0。
    Listed(u32),
    /// `mountinfo` に出ないパイプの所。
    Pipes,
    /// `mountinfo` に出ないソケットの所。
    Sockets,
    /// `mountinfo` に出ない名前の無い節の所。
    Anonymous,
    /// `mountinfo` に出ない名前空間の所。
    Namespaces,
}

/// 記述子一つの様子。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Detail {
    /// 位置と旗と番号だけで言い尽くせるもの。
    Plain(Details),
    /// 数を数える口や epoll のように、中身の行も持つもの。
    Untold,
    /// 開いていない。
    Closed,
}

impl<S: Store> Files<S> {
    /// プロセス `process` の記述子 `fd` の様子。居ないか終わったプロセスには、記述子が無い。
    ///
    /// # 契約
    /// - 後: 開いたものの位置と旗と指す先 @test(descriptor_details_match_linux)
    pub fn detail(&self, process: Process, fd: i32) -> Answer<Detail> {
        let held = if process == self.tree.process() {
            None
        } else if let Some((_, descriptors)) = self.others.get(&process) {
            Some(descriptors)
        } else {
            return Ok(Detail::Closed);
        };
        let Some((description, id, close_on_exec)) = self.table.entry(held, fd)? else { return Ok(Detail::Closed) };
        match description.target {
            Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) => Ok(Detail::Untold),
            target @ (Target::Node(_) | Target::Fifo { .. } | Target::Terminal { .. } | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Outside(_) | Target::Socket(_) | Target::Inet(_) | Target::Route(_)) => {
                let (shown, holder) = (self.shown_target(target)?, self.holder_of(id, target)?);
                Ok(Detail::Plain(Details { offset: description.offset, opened: description.opened, close_on_exec, shown, holder }))
            }
        }
    }

    /// 番号 `description` の開いたものの指す先 `target` を持つ繋ぎ。
    fn holder_of(&self, description: u64, target: Target) -> Answer<Holder> {
        Ok(match self.volume_of(target)?.mounted {
            Mounted::Pipes => Holder::Pipes,
            Mounted::Sockets => Holder::Sockets,
            Mounted::Anonymous => Holder::Anonymous,
            Mounted::Namespaces => Holder::Namespaces,
            Mounted::Root | Mounted::Processes | Mounted::Devices | Mounted::System | Mounted::Shared | Mounted::Temporary(_) => match target {
                Target::Node(node) | Target::Fifo { node, .. } | Target::Terminal { node, .. } => Holder::Listed(self.tree.mounts.opened_at(description, node).mount.number()),
                Target::PipeRead(_) | Target::PipeWrite(_) | Target::Outside(_) | Target::Socket(_) | Target::Inet(_) | Target::Route(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) => {
                    return Err(Failure::Broken("名前の無いものが木の中にある"));
                }
            },
        })
    }
}
