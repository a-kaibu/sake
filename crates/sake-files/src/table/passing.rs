//! 開いたものを、ソケットを通して別の記述子の表へ渡す (`SCM_RIGHTS`)。届く途中の一つも、持つものに数える。

use sake_net_core::local::Taken;

use crate::{Answer, Case, Failure};

use super::{Descriptor, Table, Target};

impl Table {
    /// 記述子 `fds` の指す開いたものを、流れのソケット `from` の相手へ `data` に添えて送る。
    ///
    /// 渡したものがさらに開いたものを運んでいると、閉じても片付かない輪ができうる (Linux はごみ集めで片付ける) ので、
    /// 相手そのものと、届く途中の開いたものを持つソケットを渡すのは、扱わない使い方。
    pub(crate) fn send_carrying(&mut self, from: u64, data: &[u8], fds: &[i32]) -> Answer<usize> {
        let peer = self.pairs.peer(from);
        let mut carried = Vec::with_capacity(fds.len());
        for &fd in fds {
            self.located(fd)?;
            let id = self.description_id(fd)?;
            if let Target::Socket(socket) = self.located(fd)?.target
                && (Some(socket) == peer || self.pairs.carrying(socket))
            {
                return Err(Failure::Unmeasured(Case::MessagePeer));
            }
            carried.push(id);
        }
        // (送れなければ、持つものの数は変わらない)
        let sent = self.pairs.send_carrying(from, data, carried.clone())?;
        if sent.unsent.is_empty() {
            for id in carried {
                self.add_holder(id)?;
            }
        }
        Ok(sent.length)
    }

    /// 開いたもの `id` を持つものが一つ増える。
    pub(crate) fn add_holder(&mut self, id: u64) -> Answer<()> {
        let held = self.descriptions.get_mut(&id).ok_or(Failure::Broken("渡すものが無い"))?;
        held.holders = held.holders.checked_add(1).ok_or(Failure::Broken("記述子の数が多すぎる"))?;
        Ok(())
    }

    /// 流れのソケット `at` から読む。運ばれてきた開いたものは、片付けるまで持つものに数えたまま返す。
    pub(crate) fn take_carrying(&mut self, at: u64, out: &mut [u8]) -> Answer<Taken> {
        Ok(self.pairs.take(at, out)?)
    }

    /// 受け手の無くなった開いたものを、片付ける待ちに入れる。
    pub(crate) fn orphan(&mut self, carried: impl IntoIterator<Item = u64>) {
        self.orphaned.extend(carried);
    }

    /// 片付ける待ちの開いたものを取り出す。
    pub(crate) fn take_orphaned(&mut self) -> Option<u64> {
        self.orphaned.pop()
    }

    /// 運ばれてきた開いたもの `id` を、今のプロセスの空いている記述子に置く。空きが無ければ `None`。
    pub(crate) fn install(&mut self, id: u64, close_on_exec: bool) -> Option<i32> {
        let fd = self.lowest(0).ok()?;
        self.insert(fd, id, close_on_exec);
        Some(fd)
    }

    /// 持つものに数えた開いたもの `id` を、空いている記述子 `fd` に置く。
    pub(crate) fn insert(&mut self, fd: i32, id: u64, close_on_exec: bool) {
        self.descriptors.hold(fd);
        self.descriptors.0.insert(fd, Descriptor { description: id, close_on_exec });
        self.changes = self.changes.saturating_add(1);
    }
}
