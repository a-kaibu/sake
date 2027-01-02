//! `IOSQE_IO_DRAIN` で並んだ鎖。前の要求の答えが置かれたら、出したスレッドの次にすることにする。

use sake_linux_core::uring::{Backlog, Barrier, Drains};

use super::chain::{Link, Step};
use super::state::Instance;

/// 並んで待つ鎖。
#[derive(Debug)]
pub(super) struct Held {
    pub(super) links: Vec<Link>,
    submitter: Submitter,
    barrier: Barrier,
}

/// 並んだ鎖を受け付けたスレッドが残っているか。
#[derive(Clone, Copy, Debug)]
enum Submitter {
    Alive(u32),
    Gone,
}

/// 受け付け終えた鎖の長さ (要求の列から取り出した数) と、待つか。
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Taking {
    pub(super) length: u32,
    pub(super) drains: Drains,
}

impl Taking {
    /// 要求を一つ足す。
    pub(super) const fn add(&mut self, drains: Drains) {
        self.length = self.length.saturating_add(1);
        if matches!(drains, Drains::Yes) {
            self.drains = Drains::Yes;
        }
    }
}

impl Instance {
    /// 鎖を並べる必要があれば並べて `None`、すぐ始めるなら返す。
    pub(super) fn hold(&mut self, links: Vec<Link>, thread: u32, Taking { length, drains }: Taking) -> Option<Vec<Link>> {
        let backlog = if self.held.is_empty() { Backlog::Empty } else { Backlog::Waiting };
        let finished = self.ring.finished();
        let Some(barrier) = self.draining.hold(length, drains, backlog, finished) else { return Some(links) };
        self.held.push_back(Held { links, submitter: Submitter::Alive(thread), barrier });
        None
    }

    /// 始められる鎖を、次にすることにする。移したものがあれば真。
    pub(super) fn release_held(&mut self) -> bool {
        let mut released = false;
        while self.held.front().is_some_and(|held| held.barrier.open(self.ring.finished())) {
            let Some(Held { links, submitter, .. }) = self.held.pop_front() else { break };
            self.ready.push_back(match submitter {
                Submitter::Alive(thread) => Step::Run { links, thread },
                Submitter::Gone => Step::Post(super::abandoning::orphaned(&links)),
            });
            released = true;
        }
        released
    }

    /// 終わったスレッドの並んだ鎖は並んだまま残り、始められる時に失敗になる。
    pub(super) fn abandon_held(&mut self, alive: &impl Fn(u32) -> bool) {
        for held in &mut self.held {
            if let Submitter::Alive(thread) = held.submitter
                && !alive(thread)
            {
                held.submitter = Submitter::Gone;
            }
        }
    }
}
