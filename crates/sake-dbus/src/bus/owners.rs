//! 名前の持ち主と、待つ接続の列。場合分けは本物の `bus/services.c` と同じ。

use sake_num::{Absent, OrAbsent as _};

use super::route::string;
use super::{Bus, Peer};
use crate::names::BusName;

/// `RequestName` の旗。
const ALLOW_REPLACEMENT: u32 = 1;
const REPLACE_EXISTING: u32 = 2;
const DO_NOT_QUEUE: u32 = 4;

/// 名前を持つか、待つ接続。
#[derive(Clone, Copy, Debug)]
pub(super) struct Owner {
    pub(super) peer: Peer,
    flags: u32,
}

impl Bus {
    pub(super) fn changed(&mut self, name: &str, old: &str, new: &str) {
        self.signal(None, "NameOwnerChanged", vec![string(name), string(old), string(new)]);
    }

    pub(super) fn unique(&self, peer: Peer) -> String {
        let name = self.peers.get(&peer).and_then(|connection| connection.name.as_ref());
        name.map(|name| name.as_str().to_owned()).absent(Absent::NotFound, String::new())
    }

    /// 名前の持ち主が `old` から `new` に移ったことを知らせる。閉じている接続には `NameLost` を作らない。
    pub(super) fn moved(&mut self, name: &str, old: Option<Peer>, new: Option<Peer>) {
        if let Some(old) = old.filter(|old| Some(*old) != self.closing) {
            self.signal(Some(old), "NameLost", vec![string(name)]);
        }
        let [from, to] = [old, new].map(|peer| peer.map(|peer| self.unique(peer)).absent(Absent::Empty, String::new()));
        self.changed(name, &from, &to);
        if let Some(new) = new {
            self.signal(Some(new), "NameAcquired", vec![string(name)]);
        }
    }

    /// 接続に名前を付ける。
    pub(super) fn greet(&mut self, peer: Peer) -> Option<BusName> {
        let name = BusName::new(&format!(":1.{}", self.named)).ok()?;
        self.named = self.named.wrapping_add(1);
        self.peers.get_mut(&peer)?.name = Some(name.clone());
        Some(name)
    }

    /// `name` の列に並んだ順を覚える (閉じる時に、新しい順に手放す)。
    pub(super) fn holding(&mut self, peer: Peer, name: &BusName) {
        if let Some(connection) = self.peers.get_mut(&peer)
            && !connection.owned.contains(name)
        {
            connection.owned.push(name.clone());
        }
    }

    pub(super) fn forget(&mut self, peer: Peer, name: &BusName) {
        if let Some(connection) = self.peers.get_mut(&peer) {
            connection.owned.retain(|owned| owned != name);
        }
    }

    /// `RequestName` の結果の番号。場合分けは本物の `bus_registry_acquire_service` と同じ。
    pub(super) fn request(&mut self, peer: Peer, name: &BusName, flags: u32) -> u32 {
        let queue = self.names.entry(name.clone()).or_default();
        let wanted = Owner { peer, flags };
        let Some(&first) = queue.first() else {
            queue.push(wanted);
            self.holding(peer, name);
            self.moved(name.as_str(), None, Some(peer));
            return 1;
        };
        if first.peer == peer {
            if let Some(owner) = queue.first_mut() {
                owner.flags = flags;
            }
            return 4;
        }
        let replaces = flags & REPLACE_EXISTING != 0;
        let replaceable = replaces && first.flags & ALLOW_REPLACEMENT != 0;
        if flags & DO_NOT_QUEUE != 0 && !replaceable {
            queue.retain(|owner| owner.peer != peer);
            self.forget(peer, name);
            return 3;
        }
        // 置き換えを望むなら先頭の次に、そうでなければ末尾に並ぶ。並んでいて望まなければ場所は変えない。
        match queue.iter().position(|owner| owner.peer == peer) {
            Some(at) if !replaces => {
                if let Some(owner) = queue.get_mut(at) {
                    owner.flags = flags;
                }
            }
            found => {
                if let Some(at) = found {
                    queue.remove(at);
                }
                if replaces {
                    queue.insert(1, wanted);
                } else {
                    queue.push(wanted);
                }
            }
        }
        if !replaceable {
            self.holding(peer, name);
            return 2;
        }
        queue.retain(|owner| owner.peer != first.peer);
        let dropped = first.flags & DO_NOT_QUEUE != 0;
        if !dropped {
            queue.insert(1, first);
        }
        if dropped {
            self.forget(first.peer, name);
        }
        self.holding(peer, name);
        self.moved(name.as_str(), Some(first.peer), Some(peer));
        1
    }

    /// `ReleaseName` の結果の番号。
    pub(super) fn release(&mut self, peer: Peer, name: &BusName) -> u32 {
        let Some(queue) = self.names.get_mut(name) else { return 2 };
        if !queue.iter().any(|owner| owner.peer == peer) {
            return 3;
        }
        let held = queue.first().is_some_and(|owner| owner.peer == peer);
        queue.retain(|owner| owner.peer != peer);
        let next = queue.first().map(|owner| owner.peer);
        let emptied = queue.is_empty();
        self.forget(peer, name);
        if emptied {
            self.names.remove(name);
        }
        if held {
            self.moved(name.as_str(), Some(peer), next);
        }
        1
    }
}
