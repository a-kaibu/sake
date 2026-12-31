//! 時刻を残す。

use super::{NodeId, Reached, Tree};
use crate::notice::Change;
use crate::times::{Time, Times, Touch};
use crate::{Answer, Failure, Reading};

impl Tree {
    /// この後の操作の時刻を決める。
    pub(crate) const fn set_now(&mut self, now: Time) {
        self.now = now;
    }

    /// 今の時刻。
    pub(crate) const fn now(&self) -> Time {
        self.now
    }

    /// 読んだことを残す。
    pub(crate) fn accessed(&mut self, id: NodeId, reading: Reading) -> Answer<()> {
        let now = self.now;
        let node = self.nodes.get_mut(&id).ok_or(Failure::Broken("番号のものが木に無い"))?;
        match reading {
            Reading::Deferred => node.unnoted |= Times::stored(node.times.accessed) < Times::stored(node.times.modified),
            Reading::Relative | Reading::Always => node.times.note_read(now, reading),
        }
        Ok(())
    }

    /// ものの時刻。
    pub(crate) fn times(&self, id: NodeId) -> Answer<Times> {
        Ok(self.node(id)?.times)
    }

    /// 残していない読んだ時刻を、今の時刻で残す。
    pub(crate) fn look(&mut self, id: NodeId) -> Answer<()> {
        let now = self.now;
        let node = self.node_mut(id)?;
        if std::mem::take(&mut node.unnoted) {
            node.times.accessed = now;
        }
        Ok(())
    }

    /// 状態を変えたことを残す。
    pub(super) fn altered(&mut self, id: NodeId) -> Answer<()> {
        self.look(id)?;
        let now = self.now;
        self.node_mut(id)?.times.changed = now;
        Ok(())
    }

    /// 時刻を頼まれた値にする。
    pub(crate) fn touch(&mut self, reached: &Reached, touch: Touch, reading: Reading) -> Answer<()> {
        let now = self.now;
        let node = self.nodes.get_mut(&reached.node).ok_or(Failure::Broken("番号のものが木に無い"))?;
        node.unnoted = false;
        node.times.touch(touch, now);
        // (macOS は、作る前に変えたことになるものを、その時に作ったことにする)
        if reading == Reading::Deferred && Times::stored(node.times.modified) < Times::stored(node.times.born) {
            node.times.born = node.times.modified;
        }
        match Change::of_touch(touch) {
            Some(change) => self.tell(reached, change),
            None => Ok(()),
        }
    }

    /// 内容を変えたことを残して知らせる。
    pub(crate) fn modified(&mut self, reached: &Reached) -> Answer<()> {
        self.written(reached.node)?;
        self.tell(reached, Change::Modified)
    }
}
