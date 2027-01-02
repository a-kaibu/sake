//! 待ち受けと、外の相手とつなぐ側。

use crate::terminal::Waking;
use sake_net_core::inet::{Claim as PortClaim, Endpoint, Ports, Transport};
use sake_net_core::inet::attempts::{Attempt, Unreached};
use sake_net_core::inet::datagrams::Datagram;
use sake_net_core::inet::streams::{Arrived, Parting};
use sake_net_core::local::{Arrival, Ends, Listeners};
use sake_num::{Absent, OrAbsent as _};

use crate::Answer;
use crate::shown::SocketKind;

use super::{Opened, READABLE_NOW, Table, Target};
use super::kinds::{Linked, Socket, TcpOptions};
use super::status::{Access, Status};

impl Table {
    pub(crate) const fn listeners(&self) -> &Listeners {
        &self.listeners
    }

    /// `client` を `to` に待ち受ける `server` の列につなぐ。列が一杯なら `false`。
    pub(crate) fn internet_queue(&mut self, client: u64, server: u64, to: Endpoint) -> Answer<bool> {
        if self.listeners.full(server)? {
            return Ok(false);
        }
        let end = self.fresh()?;
        // (受けた側は、待ち受ける側の設定を引き継ぐ)
        let (reuse, keepalive, tcp) = self.internet.get(&server).map(|socket| (socket.reuse, socket.keepalive, socket.tcp)).absent(Absent::NotFound, (false, false, TcpOptions::default()));
        self.internet.insert(end, Socket { reuse, keepalive, tcp, ..Socket::new(SocketKind::Stream) });
        // (ループバックへの接続の送り元は 127.0.0.1)
        let local = Endpoint { address: [127, 0, 0, 1], port: self.ports.endpoint(client).port };
        self.linked.insert(client, Linked { local, remote: to });
        self.linked.insert(end, Linked { local: to, remote: local });
        if let Some(&owner) = self.owners.get(&server) {
            self.owners.insert(end, owner);
        }
        self.ports.adopt(end, PortClaim { transport: Transport::Stream, wanted: to, reuse });
        self.streams.join(Ends { first: client, second: end });
        self.listeners.push(Arrival { server, end })?;
        // (つないだ側が先につながり、待ち受ける側の列には後で入る)
        self.stir(client, u32::MAX);
        self.stir(server, READABLE_NOW);
        self.alert_socket(client, Waking::Output);
        self.alert_socket(server, Waking::Input);
        self.touch();
        Ok(true)
    }

    /// 待っている `AF_INET` の接続を一つ取り出して、空いている記述子に開く。無ければ `None`。
    pub(crate) fn internet_accept(&mut self, server: u64, status: Status, close_on_exec: bool) -> Answer<Option<i32>> {
        let fd = self.lowest(0)?;
        let Some(end) = self.listeners.pop(server)? else { return Ok(None) };
        self.open(fd, Target::Inet(end), Opened { access: Access::ReadWrite, status, written: false, kept: 0 }, close_on_exec)?;
        self.admit(server)?;
        Ok(Some(fd))
    }

    pub(crate) const fn ports(&self) -> &Ports {
        &self.ports
    }

    pub(crate) const fn ports_mut(&mut self) -> &mut Ports {
        &mut self.ports
    }

    /// ホストが持つ、相手の無いソケットを置く。
    pub(crate) fn hosted_socket(&mut self, kind: SocketKind) -> Answer<u64> {
        let id = self.fresh()?;
        self.sockets.insert(id, Socket::new(kind));
        self.hosted.push(id);
        Ok(id)
    }

    /// ホストの持つ `id` を放す。持っていなければ偽。
    pub(crate) fn hosted_leave(&mut self, id: u64) -> bool {
        if !self.hosted.contains(&id) {
            return false;
        }
        self.hosted.retain(|held| *held != id);
        self.leave(Target::Socket(id));
        self.touch();
        true
    }

    /// 外へのつなぎをホストが引き受ける。
    pub(crate) const fn open_network(&mut self, source: [u8; 4]) {
        self.networked = Some(source);
    }

    pub(crate) const fn network_source(&self) -> Option<[u8; 4]> {
        self.networked
    }

    pub(crate) const fn networked(&self) -> bool {
        self.networked.is_some()
    }

    /// 外からの伝文を積む。
    pub(crate) fn datagram_arrived(&mut self, id: u64, datagram: Datagram) {
        self.datagrams.arrive(id, datagram);
        self.stir(id, READABLE_NOW);
        self.alert_socket(id, Waking::Input);
        self.touch();
    }

    /// 外への伝文が届かなかったことを残す。
    pub(crate) fn datagram_bounced(&mut self, id: u64, why: Unreached) {
        self.datagrams.bounce(id, why);
        self.stir(id, u32::MAX);
        self.alert_socket(id, Waking::Error);
        self.touch();
    }

    /// ホストの返事か相手の内容で進みうる、外との接続があるか。
    pub(crate) fn networking(&self) -> bool {
        !self.remote.is_empty() || self.attempts.dialing() || self.datagrams.awaiting()
    }

    /// 返事を待っている `client` を、外の相手の端につなぐ。待っていなければ `None`。
    pub(crate) fn remote_join(&mut self, client: u64, local: Endpoint) -> Answer<Option<u64>> {
        let Some(Attempt::Dialing { to, .. }) = self.attempts.of(client) else { return Ok(None) };
        let end = self.fresh()?;
        self.linked.insert(client, Linked { local, remote: to });
        self.streams.join(Ends { first: client, second: end });
        self.attempts.set(client, Attempt::Connected);
        self.remote.push(end);
        self.stir(client, u32::MAX);
        self.alert_socket(client, Waking::Output);
        self.touch();
        Ok(Some(end))
    }

    /// 返事を待っている `client` に、届かなかったことを残す。
    pub(crate) fn remote_fail(&mut self, client: u64, why: Unreached) {
        if matches!(self.attempts.of(client), Some(Attempt::Dialing { .. })) {
            self.attempts.set(client, Attempt::Failed { why, told: false });
            self.stir(client, u32::MAX);
            self.alert_refused(client);
            self.touch();
        }
    }

    /// 外の相手の端 `end` を閉じる。
    pub(crate) fn remote_leave(&mut self, end: u64) {
        self.remote.retain(|held| *held != end);
        let finished_before = self.streams.halves(end).write;
        if let Some(Parting { told: (peer, arrived), .. }) = self.streams.close(end) {
            if !finished_before || matches!(arrived, Arrived::Reset) {
                self.stir(peer, u32::MAX);
            }
            match arrived {
                Arrived::End => {
                    self.finish_arrived(peer);
                    if !finished_before {
                        self.alert_finished(peer);
                    }
                }
                Arrived::Reset => {
                    self.ports.forget_remnant(peer);
                    self.alert_socket(peer, Waking::Error);
                }
            }
        }
        self.touch();
    }

    /// 外の相手の端 `end` が切断した。
    pub(crate) fn remote_abort(&mut self, end: u64) {
        self.remote.retain(|held| *held != end);
        self.stir_far(end, u32::MAX);
        self.alert_far(end, Waking::Error);
        self.streams.abort(end);
        self.touch();
    }

    /// ホストの持つソケットがあるか。
    pub(crate) const fn hosting(&self) -> bool {
        !self.hosted.is_empty()
    }

    /// ホストの待ち受けの列から一つ取り出す。
    pub(crate) fn host_accept(&mut self, server: u64) -> Answer<Option<u64>> {
        let Some(end) = self.listeners.pop(server)? else { return Ok(None) };
        self.hosted.push(end);
        self.pairs.host(end)?;
        self.touch();
        Ok(Some(end))
    }
}
