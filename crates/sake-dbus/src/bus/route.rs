//! 伝文の配り方: 宛先とマッチの規則、返事を待つ呼び出し、バスの作る伝文。

use super::{Bus, Closed, DRIVER, Link, Peer, Stopped, Waiting};
use sake_num::{Absent, OrAbsent as _};

use crate::Endian;
use crate::message::{Kind, Message, NO_AUTO_START, NO_REPLY_EXPECTED};
use crate::names::{BusName, Interface, Member, ObjectPath};
use crate::value::{Atom, Value};

/// バスの道。
const DRIVER_PATH: &str = "/org/freedesktop/DBus";

/// バスの返事と、失敗の名前。
pub(super) type Answer = Result<Vec<Value>, &'static str>;

pub(super) fn string(text: &str) -> Value {
    Value::Atom(Atom::String(text.to_owned()))
}

impl Bus {
    /// 接続を閉じて、持っていた名前を次の接続に渡す。
    pub fn disconnect(&mut self, peer: Peer) {
        let Some(connection) = self.peers.get(&peer) else { return };
        let (name, owned) = (connection.name.clone(), connection.owned.clone());
        self.closing = Some(peer);
        for owned in owned.into_iter().rev() {
            self.release(peer, &owned);
        }
        self.peers.remove(&peer);
        if let Some(name) = name {
            self.changed(name.as_str(), name.as_str(), "");
        }
        self.closing = None;
        // 応える側が居なくなった呼び出しには、バスが誤りを返す。
        let waiting = core::mem::take(&mut self.waiting);
        let (lost, kept): (Vec<Waiting>, Vec<Waiting>) = waiting.into_iter().filter(|waiting| waiting.caller != peer).partition(|waiting| waiting.callee == peer);
        self.waiting = kept;
        // 本物は、新しい呼び出しから返す。
        for waiting in lost.into_iter().rev() {
            self.answer(waiting.caller, waiting.serial, Err("org.freedesktop.DBus.Error.NoReply"));
        }
    }

    /// 宛先 `name` を今受け取る接続。
    pub(super) fn holder(&self, name: &str) -> Option<Peer> {
        let unique = self.peers.iter().find(|(_, connection)| connection.name.as_ref().is_some_and(|known| known.as_str() == name));
        unique.map(|(peer, _)| *peer).or_else(|| self.names.iter().find(|(known, _)| known.as_str() == name).and_then(|(_, queue)| queue.first()).map(|owner| owner.peer))
    }

    /// `peer` の送った伝文を、宛先とマッチの規則に従って配る。
    pub(super) fn route(&mut self, peer: Peer, mut message: Message) -> Result<Result<(), Closed>, Stopped> {
        let driver = message.destination.as_ref().is_some_and(|name| name.as_str() == DRIVER);
        let hello = driver && matches!(&message.kind, Kind::Call { member, .. } if member.as_str() == "Hello");
        let name = self.peers.get(&peer).and_then(|connection| connection.name.clone());
        // 名前をもらうまでは、`Hello` だけを送れる。
        if name.is_none() && !hello {
            return Ok(Err(Closed::Protocol));
        }
        message.sender = name;
        // 送り手を書き足して長さの上限を超える伝文は、配れない。
        if message.encode(Endian::Little).is_err() {
            return Ok(Err(Closed::Protocol));
        }
        if message.destination.is_none() && !matches!(message.kind, Kind::Signal { .. }) {
            if matches!(&message.kind, Kind::Call { interface: Some(interface), .. } if interface.as_str() == "org.freedesktop.DBus.Peer") {
                return Err(Stopped("org.freedesktop.DBus.Peer".to_owned()));
            }
            return Ok(Err(Closed::Protocol));
        }
        if driver {
            // バスへの呼び出しは、応えられた時だけ、応えた後で盗み聞きの規則に当てる。
            if self.drive(peer, &message)? {
                message.sender = self.peers.get(&peer).and_then(|connection| connection.name.clone());
                self.broadcast(peer, &message);
            }
            return Ok(Ok(()));
        }
        match message.destination.as_ref().map(|name| self.holder(name.as_str())) {
            Some(Some(to)) => {
                match &message.kind {
                    Kind::Call { .. } if message.flags & NO_REPLY_EXPECTED == 0 => self.waiting.push(Waiting { caller: peer, callee: to, serial: message.serial }),
                    Kind::Return { reply_to } | Kind::Error { reply_to, .. } => {
                        self.waiting.retain(|waiting| (waiting.caller, waiting.callee, waiting.serial) != (to, peer, *reply_to));
                    }
                    Kind::Call { .. } | Kind::Signal { .. } => {}
                }
                self.broadcast(peer, &message);
                self.deliver(to, &message);
            }
            // 宛先が居なければ、盗み聞きにも届かない。返事を求めない伝文にも、誤りは返る。
            Some(None) => {
                let error = if message.flags & NO_AUTO_START == 0 { "org.freedesktop.DBus.Error.ServiceUnknown" } else { "org.freedesktop.DBus.Error.NameHasNoOwner" };
                self.answer(peer, message.serial, Err(error));
            }
            None => self.broadcast(peer, &message),
        }
        Ok(Ok(()))
    }

    /// マッチの規則に当たる接続に送る。宛先の接続には別に届けるので除く。
    pub(super) fn broadcast(&mut self, from: Peer, message: &Message) {
        let destination = message.destination.as_ref().and_then(|name| self.holder(name.as_str()));
        let sends = |wanted: &str| message.sender.as_ref().is_some_and(|sender| sender.as_str() == wanted) || self.holder(wanted) == Some(from);
        let receives = |wanted: &str| {
            message.destination.as_ref().is_some_and(|name| name.as_str() == wanted || destination.is_some_and(|to| self.holder(wanted) == Some(to)))
        };
        let takers: Vec<Peer> = self
            .peers
            .iter()
            .filter(|(peer, connection)| Some(**peer) != destination && connection.rules.iter().any(|rule| rule.matches(message, sends, receives)))
            .map(|(peer, _)| *peer)
            .collect();
        for peer in takers {
            self.deliver(peer, message);
        }
    }

    pub(super) fn deliver(&mut self, peer: Peer, message: &Message) {
        let Some(connection) = self.peers.get_mut(&peer) else { return };
        match &mut connection.link {
            // 認証を終える前の接続には届けない。
            Link::Auth(_) => {}
            // 書けない長さの伝文は `route` が断っていて、バスの作る伝文は短い。
            Link::Messages => {
                if let Ok(bytes) = message.encode(Endian::Little) {
                    connection.outgoing.extend(bytes);
                }
            }
            Link::Local(queue) => queue.push_back(message.clone()),
        }
    }

    /// バスの作る伝文を送る。宛先があればその接続だけに、無ければマッチの規則に当たる全ての接続に届ける。
    pub(super) fn emit(&mut self, to: Option<Peer>, kind: Kind, body: Vec<Value>) {
        self.serial = self.serial.checked_add(1).absent(Absent::OutOfRange, 1);
        let destination = to.and_then(|peer| self.peers.get(&peer)).and_then(|connection| connection.name.clone());
        let message = Message { kind, flags: NO_REPLY_EXPECTED, serial: self.serial, destination, sender: BusName::new(DRIVER).ok(), body };
        match to {
            Some(to) => self.deliver(to, &message),
            None => self.broadcast(Peer(u32::MAX), &message),
        }
    }

    pub(super) fn answer(&mut self, to: Peer, reply_to: u32, answer: Answer) {
        match answer {
            Ok(body) => self.emit(Some(to), Kind::Return { reply_to }, body),
            Err(name) => {
                if let Ok(name) = Interface::new(name) {
                    self.emit(Some(to), Kind::Error { name, reply_to }, Vec::new());
                }
            }
        }
    }

    /// バスのシグナル。
    pub(super) fn signal(&mut self, to: Option<Peer>, member: &str, body: Vec<Value>) {
        let (Ok(path), Ok(interface), Ok(member)) = (ObjectPath::new(DRIVER_PATH), Interface::new(DRIVER), Member::new(member)) else { return };
        self.emit(to, Kind::Signal { path, interface, member }, body);
    }
}
