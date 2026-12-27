//! 同じプロセスの中のサービス。バイト列を介さずに、伝文を送って受け取る。バスから見ると、`Hello` の後で
//! `RequestName` を呼んだ接続と同じ。

use std::collections::VecDeque;

use super::{Bus, Closed, Link, Peer, Stopped};
use crate::message::Message;
use crate::names::BusName;

impl Bus {
    /// 名前 `name` を持つ、同じプロセスの中のサービス。届いた伝文は [`Bus::next`] で受け取る。
    pub fn local(&mut self, name: &BusName) -> Peer {
        let peer = self.add(Link::Local(VecDeque::default()));
        if let Some(unique) = self.greet(peer) {
            self.moved(unique.as_str(), None, Some(peer));
        }
        self.request(peer, name, 0);
        peer
    }

    /// 接続 `peer` の `Hello` でもらった名前。
    #[must_use]
    pub fn name_of(&self, peer: Peer) -> Option<&BusName> {
        self.peers.get(&peer)?.name.as_ref()
    }

    /// 中のサービス `peer` に届いた次の伝文。
    pub fn next(&mut self, peer: Peer) -> Option<Message> {
        match self.peers.get_mut(&peer) {
            Some(connection) => match &mut connection.link {
                Link::Local(queue) => queue.pop_front(),
                Link::Auth(_) | Link::Messages => None,
            },
            None => None,
        }
    }

    /// 中のサービス `peer` が伝文を送る。接続を切られる伝文なら `Ok(Err(..))`。
    pub fn send(&mut self, peer: Peer, message: Message) -> Result<Result<(), Closed>, Stopped> {
        match self.peers.get(&peer) {
            Some(connection) if matches!(connection.link, Link::Local(_)) => self.route(peer, message),
            _ => Ok(Err(Closed::Protocol)),
        }
    }
}
