//! `SO_REUSEPORT` の組の頼み。

use sake_net_core::inet::Group;
use sake_num::{Absent, OrAbsent as _};

use crate::{Answer, Joining};

use super::{Table, Target};

impl Table {
    /// ソケット `fd` の組の頼み。
    pub(crate) fn group(&self, fd: i32) -> Answer<Group> {
        self.socket_of(fd).map(|socket| socket.group)
    }

    /// 組に入るか抜ける。組は、ソケットを作った利用者ごと。
    pub(crate) fn set_group(&mut self, fd: i32, joining: Joining) -> Answer<()> {
        let inet = match self.description(fd)?.target {
            Target::Inet(id) => Some(id),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Socket(_) | Target::Route(_) | Target::Outside(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) | Target::Terminal { .. } => None,
        };
        let owner = inet.and_then(|id| self.owners.get(&id).copied()).absent(Absent::NotFound, 0);
        let group = match joining {
            Joining::Join => Group::Joined { owner },
            Joining::Leave => Group::Alone,
        };
        if let Some(id) = inet {
            self.ports.group(id, group);
        }
        self.socket_of_mut(fd)?.group = group;
        self.touch();
        Ok(())
    }
}
