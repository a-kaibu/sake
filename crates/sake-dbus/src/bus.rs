//! 一つのバス (「Message Bus Specification」)。接続ごとのバイト列を受けてバイト列を返す。サービスの起動と、監視と、
//! 相手の身元の問い合わせは扱わず、[`Stopped`] で止める。
//!
//! 正しさは dbus-daemon で決める: 同じ操作の列を両方に送り、届く伝文を比べる (tests/bus.rs)。

mod auth;
mod driver;
mod local;
mod owners;
mod route;
mod rule;

use std::collections::VecDeque;

use sake_ordered::BTreeMap;

use self::auth::{Auth, Step};
use self::owners::Owner;
use self::rule::Rule;
use crate::message::{self, Message};
use crate::names::BusName;

/// バスの名。
const DRIVER: &str = "org.freedesktop.DBus";

/// 一つの接続。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Peer(u32);

/// 扱わない使い方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stopped(
    /// 呼ばれたメソッド。
    pub String,
);

/// 接続を切る理由 (バスはそのほかの接続を続ける)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    /// 認証か伝文の並びがおかしいか、許されない伝文を送った。
    Protocol,
}

#[derive(Debug)]
enum Link {
    Auth(Auth),
    Messages,
    /// 同じプロセスの中のサービス。届いた伝文を並べて持つ。
    Local(VecDeque<Message>),
}

#[derive(Debug)]
struct Connection {
    link: Link,
    /// 届いたが、まだ一つ分に足りないバイト。
    pending: Vec<u8>,
    /// クライアントへ送るバイト。
    outgoing: Vec<u8>,
    /// `Hello` でもらった名前。
    name: Option<BusName>,
    rules: Vec<Rule>,
    /// 持つか待っている名前を、並んだ順に。
    owned: Vec<BusName>,
}

/// まだ返事の無い呼び出し。
#[derive(Clone, Copy, Debug)]
struct Waiting {
    caller: Peer,
    callee: Peer,
    serial: u32,
}

/// バス。
#[derive(Debug)]
pub struct Bus {
    /// 認証で受ける利用者の番号。
    user: u32,
    /// バスの番号 (32 桁の 16 進)。
    guid: String,
    peers: BTreeMap<Peer, Connection>,
    next: u32,
    /// 付けた名前の数。
    named: u32,
    /// 名前ごとの持ち主と、待つ接続の列 (先頭が持ち主)。
    names: BTreeMap<BusName, Vec<Owner>>,
    /// バスの送る伝文の番号。
    serial: u32,
    /// 閉じている途中の接続。
    closing: Option<Peer>,
    /// 返事を待つ呼び出し。
    waiting: Vec<Waiting>,
}

impl Bus {
    /// 利用者 `user` の接続を受ける、番号 `guid` のバス。
    #[must_use]
    pub fn new(user: u32, guid: u128) -> Bus {
        Bus { user, guid: format!("{guid:032x}"), peers: BTreeMap::new(), next: 0, named: 0, names: BTreeMap::new(), serial: 0, closing: None, waiting: Vec::new() }
    }

    /// 新しい接続。認証から始まる。
    pub fn connect(&mut self) -> Peer {
        self.add(Link::Auth(Auth::Nul))
    }

    fn add(&mut self, link: Link) -> Peer {
        let peer = Peer(self.next);
        self.next = self.next.wrapping_add(1);
        self.peers.insert(peer, Connection { link, pending: Vec::new(), outgoing: Vec::new(), name: None, rules: Vec::new(), owned: Vec::new() });
        peer
    }

    /// 接続に送るバイトを取り出す。
    pub fn take(&mut self, peer: Peer) -> Vec<u8> {
        match self.peers.get_mut(&peer) {
            Some(connection) => core::mem::take(&mut connection.outgoing),
            // 閉じた接続に送るものは無い。
            None => Vec::new(),
        }
    }

    /// 接続から届いたバイトを受ける。
    pub fn receive(&mut self, peer: Peer, bytes: &[u8]) -> Result<Result<(), Closed>, Stopped> {
        let Some(connection) = self.peers.get_mut(&peer) else { return Ok(Err(Closed::Protocol)) };
        connection.pending.extend_from_slice(bytes);
        loop {
            let Some(connection) = self.peers.get_mut(&peer) else { return Ok(Err(Closed::Protocol)) };
            match connection.link {
                Link::Auth(Auth::Nul) => match connection.pending.first() {
                    None => return Ok(Ok(())),
                    Some(0) => {
                        connection.pending.remove(0);
                        connection.link = Link::Auth(Auth::Mechanism);
                    }
                    Some(_) => return Ok(Err(Closed::Protocol)),
                },
                Link::Auth(state) => {
                    let end = match Auth::end(&connection.pending) {
                        Ok(Some(end)) => end,
                        Ok(None) => return Ok(Ok(())),
                        Err(()) => return Ok(Err(Closed::Protocol)),
                    };
                    let line: Vec<u8> = connection.pending.drain(..end.saturating_add(2)).take(end).collect();
                    let Ok(line) = core::str::from_utf8(&line) else { return Ok(Err(Closed::Protocol)) };
                    match state.line(line, self.user, &self.guid) {
                        Step::Reply(next, reply) => {
                            connection.link = Link::Auth(next);
                            connection.outgoing.extend(reply.into_bytes());
                            connection.outgoing.extend(b"\r\n");
                        }
                        Step::Done => connection.link = Link::Messages,
                        Step::Refused => return Ok(Err(Closed::Protocol)),
                    }
                }
                // 中のサービスは [`Bus::send`] で送る。
                Link::Local(_) => return Ok(Err(Closed::Protocol)),
                Link::Messages => {
                    let length = match message::length(&connection.pending) {
                        Ok(Some(length)) if length <= connection.pending.len() => length,
                        Ok(_) => return Ok(Ok(())),
                        Err(_) => return Ok(Err(Closed::Protocol)),
                    };
                    let bytes: Vec<u8> = connection.pending.drain(..length).collect();
                    match message::decode(&bytes) {
                        // 知らない種類の伝文は読み捨てる。
                        Ok(None) => {}
                        Ok(Some(message)) => {
                            if let Err(closed) = self.route(peer, message)? {
                                return Ok(Err(closed));
                            }
                        }
                        Err(_) => return Ok(Err(Closed::Protocol)),
                    }
                }
            }
        }
    }

}
