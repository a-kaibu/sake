//! ゲストが外へ送る UDP の伝文を、このプロセスのソケットで運ぶ。

use std::collections::BTreeMap;
use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};

use sake_files::{Letter, Outbound, Stalled};

use super::{Alias, later, unreached};

/// このプロセスが外へ出るときの番地。経路を引くだけで、何も送らない。経路が無ければ 0.0.0.0。
pub(crate) fn source_address() -> [u8; 4] {
    // (文書用の番地 192.0.2.1 は、既定の経路に乗る)
    let route = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).and_then(|socket| {
        socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9))?;
        socket.local_addr()
    });
    match route {
        Ok(SocketAddr::V4(local)) => local.ip().octets(),
        Ok(SocketAddr::V6(_)) | Err(_) => Ipv4Addr::UNSPECIFIED.octets(),
    }
}

/// ゲストのソケット一つが外と話すソケット。`connect` した宛先へは、その宛先につないだものを使う
/// (届かない知らせを受けられる)。
pub(super) struct Talkers<S>(BTreeMap<(S, Option<SocketAddr>, bool), UdpSocket>);

/// 新しい待たないソケット。`v6` なら IPv6。
fn opened(to: Option<SocketAddr>, v6: bool) -> io::Result<UdpSocket> {
    let socket = if v6 { UdpSocket::bind((Ipv6Addr::UNSPECIFIED, 0))? } else { UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))? };
    socket.set_nonblocking(true)?;
    if let Some(to) = to {
        socket.connect(to)?;
    }
    Ok(socket)
}

/// `socket` に届いた返事を全て `sender` に届ける。何か届けば真。
fn receive<S: Copy, O: Outbound<Sender = S>>(socket: &UdpSocket, sender: S, alias: Alias, wire: &mut O, piece: &mut [u8]) -> Result<bool, Stalled> {
    let mut moved = false;
    loop {
        let (length, from) = match socket.recv_from(piece) {
            Ok(received) => received,
            Err(error) if later(&error) => return Ok(moved),
            Err(error) => {
                wire.bounce(sender, unreached(&error));
                return Ok(true);
            }
        };
        let data = piece.get(..length).ok_or(Stalled::Broken("受けた長さが入れ物を超える"))?;
        if let Some(from) = alias.inward(from) {
            wire.deliver(sender, from, data);
            moved = true;
        }
    }
}

impl<S: Copy + Ord> Talkers<S> {
    pub(super) const fn new() -> Talkers<S> {
        Talkers(BTreeMap::new())
    }

    fn post(&mut self, letter: &Letter<S>, alias: Alias) -> io::Result<()> {
        let to = alias.outward(letter.to);
        let joined = letter.connected.then_some(to);
        let socket = match self.0.entry((letter.sender, joined, to.is_ipv6())) {
            std::collections::btree_map::Entry::Occupied(held) => held.into_mut(),
            std::collections::btree_map::Entry::Vacant(free) => free.insert(opened(joined, to.is_ipv6())?),
        };
        let sent = if joined.is_some() { socket.send(&letter.data) } else { socket.send_to(&letter.data, to) };
        match sent {
            Ok(_) => Ok(()),
            // (送り口が一杯の伝文は、捨てる)
            Err(error) if later(&error) => Ok(()),
            Err(error) => Err(error),
        }
    }

    /// 伝文を出し、返事を届ける。何か運べば真。
    pub(super) fn carry<O: Outbound<Sender = S>>(&mut self, alias: Alias, wire: &mut O, piece: &mut [u8]) -> Result<bool, Stalled> {
        let mut moved = false;
        for letter in wire.letters() {
            moved = true;
            if let Err(error) = self.post(&letter, alias) {
                wire.bounce(letter.sender, unreached(&error));
            }
        }
        for (key, socket) in &self.0 {
            moved |= receive(socket, key.0, alias, wire, piece)?;
        }
        self.0.retain(|key, _| wire.listening(key.0));
        Ok(moved)
    }
}
