//! インターネットのソケットの状態。

use sake_net_core::inet::{ANY, Endpoint, InternetRow, InternetState, Lingering, Transport};
use sake_net_core::inet::attempts::{Attempt, Attempts};
use sake_net_core::inet::datagrams::Datagrams;
use sake_net_core::inet::streams::{Phase, Streams};
use sake_num::{Absent, OrAbsent as _};

use crate::{Answer, Failure, Refusal};
use crate::route::RouteKind;
use crate::shown::{pipe_number, SocketKind};

use super::{Opened, Table, Target};
use super::kinds::{Route, Socket};
use super::status::{Access, Status};

impl Table {
    /// 空いている記述子に、`AF_INET` の流れのソケットを開く。
    #[flux_rs::spec(fn(&mut Self, SocketKind, Status, bool) -> Result<i32, Failure>)]
    pub(crate) fn internet_socket(&mut self, kind: SocketKind, status: Status, close_on_exec: bool) -> Answer<i32> {
        let fd = self.lowest(0)?;
        let id = self.fresh()?;
        self.open(fd, Target::Inet(id), Opened { access: Access::ReadWrite, status, written: false, kept: 0 }, close_on_exec)?;
        self.internet.insert(id, Socket::new(kind));
        if kind == SocketKind::Datagram {
            self.datagrams.open(id);
        }
        Ok(fd)
    }

    /// `AF_INET` のソケット `id` の番地と port を放す。
    pub(super) fn forget(&mut self, id: u64) {
        self.internet.remove(&id);
        self.ports.release(id);
        self.linked.remove(&id);
        self.attempts.forget(id);
        self.datagrams.close(id);
        self.owners.remove(&id);
    }

    /// ソケット `id` の番地 (つながっていなければ持つ port、それも無ければ 0.0.0.0:0)。
    pub(crate) fn internet_local(&self, id: u64) -> Endpoint {
        match self.linked.get(&id) {
            Some(linked) => linked.local,
            // (結果をまだ受け取っていない接続は、送り元を 127.0.0.1 に決めている)
            // (外への接続の送り元は、ホストがつないで決まる)
            None if self.attempts.of(id).is_some_and(|attempt| !matches!(attempt, Attempt::Dialing { .. })) => Endpoint { address: [127, 0, 0, 1], port: self.ports.endpoint(id).port },
            None => {
                let held = self.ports.endpoint(id);
                // (相手を決めた伝文のソケットは、番地をその相手への送り元に決める)
                match self.datagrams.peer(id) {
                    Some(Endpoint { address: [127, ..], .. }) if held.address == ANY => Endpoint { address: [127, 0, 0, 1], ..held },
                    Some(_) if held.address == ANY => Endpoint { address: self.networked.absent(Absent::Unset, ANY), ..held },
                    Some(_) | None => held,
                }
            }
        }
    }

    /// 相手の終わりが `id` に届いた。先に終えていた側は、開いたままでも `TIME_WAIT` に移る。
    pub(crate) fn finish_arrived(&mut self, id: u64) {
        self.ports.linger_again(id);
        if self.streams.waited_out(id)
            && let Some(remote) = self.internet_remote(id)
        {
            let local = self.internet_local(id);
            self.ports.linger(id, local, remote, true);
        }
    }

    /// つながった相手の番地。
    pub(crate) fn internet_remote(&self, id: u64) -> Option<Endpoint> {
        self.linked.get(&id).map(|linked| linked.remote)
    }

    pub(crate) const fn streams(&self) -> &Streams {
        &self.streams
    }

    pub(crate) const fn streams_mut(&mut self) -> &mut Streams {
        &mut self.streams
    }

    /// 記述子 `fd` のソケット。
    pub(super) fn socket_of(&self, fd: i32) -> Answer<&Socket> {
        let socket = match self.description(fd)?.target {
            Target::Inet(id) => self.internet.get(&id),
            Target::Route(id) => self.routes.get(&id).map(|route| &route.socket),
            Target::Socket(id) => self.sockets.get(&id),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Outside(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Terminal { .. } => return Err(Refusal::NotSocket.into()),
        };
        socket.ok_or(Failure::Broken("ソケットが無い"))
    }

    /// 記述子 `fd` のソケットを変える。
    pub(super) fn socket_of_mut(&mut self, fd: i32) -> Answer<&mut Socket> {
        let socket = match self.description(fd)?.target {
            Target::Inet(id) => self.internet.get_mut(&id),
            Target::Route(id) => self.routes.get_mut(&id).map(|route| &mut route.socket),
            Target::Socket(id) => self.sockets.get_mut(&id),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Outside(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Terminal { .. } => return Err(Refusal::NotSocket.into()),
        };
        socket.ok_or(Failure::Broken("ソケットが無い"))
    }

    /// ソケット `fd` が番地の使い回しを頼んでいるか。
    pub(crate) fn reuse(&self, fd: i32) -> Answer<bool> {
        self.socket_of(fd).map(|socket| socket.reuse)
    }

    /// ソケット `fd` が相手の確かめを頼んでいるか。
    pub(crate) fn keepalive(&self, fd: i32) -> Answer<bool> {
        self.socket_of(fd).map(|socket| socket.keepalive)
    }

    /// 相手の確かめの頼みを変える。
    pub(crate) fn set_keepalive(&mut self, fd: i32, keepalive: bool) -> Answer<()> {
        self.socket_of_mut(fd)?.keepalive = keepalive;
        self.touch();
        Ok(())
    }

    /// 届かなかった知らせを、いつも受けるソケットか。
    pub(crate) fn reports(&self, id: u64) -> bool {
        self.internet.get(&id).is_some_and(|socket| socket.reports)
    }

    /// 届かなかった知らせの受け方を変える。`AF_UNIX` のソケットは持たない。
    pub(crate) fn set_reports(&mut self, fd: i32, reports: bool) -> Answer<()> {
        match self.description(fd)?.target {
            Target::Inet(id) => self.internet.get_mut(&id).ok_or(Failure::Broken("ソケットが無い"))?.reports = reports,
            Target::Socket(_) | Target::Route(_) => return Err(Refusal::NotSupported.into()),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Outside(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Terminal { .. } => return Err(Refusal::NotSocket.into()),
        }
        self.touch();
        Ok(())
    }

    pub(crate) fn route_socket(&mut self, kind: RouteKind, status: Status, close_on_exec: bool) -> Answer<i32> {
        let fd = self.lowest(0)?;
        let id = self.fresh()?;
        self.open(fd, Target::Route(id), Opened { access: Access::ReadWrite, status, written: false, kept: 0 }, close_on_exec)?;
        self.routes.insert(id, Route { socket: Socket::new(SocketKind::Datagram), port: 0, kind });
        self.datagrams.open(id);
        Ok(fd)
    }

    pub(crate) fn route(&self, id: u64) -> Answer<Route> {
        self.routes.get(&id).copied().ok_or(Failure::Broken("ソケットが無い"))
    }

    pub(crate) fn route_port(&self, id: u64) -> u32 {
        self.routes.get(&id).map(|route| route.port).absent(Absent::NotFound, 0)
    }

    pub(crate) fn route_bind(&mut self, id: u64, wanted: u32, process: u32) -> Answer<()> {
        let held = self.route_port(id);
        if held != 0 {
            return if wanted == 0 || wanted == held { Ok(()) } else { Err(Refusal::Invalid.into()) };
        }
        let taken = |port: u32| self.routes.values().any(|route| route.port == port);
        let port = if wanted != 0 {
            if taken(wanted) {
                return Err(Refusal::AddressInUse.into());
            }
            wanted
        } else if taken(process) {
            // (Linux は -4096 から下へ探す)
            let mut port = 4096u32.wrapping_neg();
            while taken(port) {
                port = port.wrapping_sub(1);
            }
            port
        } else {
            process
        };
        self.routes.get_mut(&id).ok_or(Failure::Broken("ソケットが無い"))?.port = port;
        self.touch();
        Ok(())
    }

    /// 番地の使い回しの頼みを変える。
    pub(crate) fn set_reuse(&mut self, fd: i32, reuse: bool) -> Answer<()> {
        if let Target::Inet(id) = self.description(fd)?.target {
            self.ports.share(id, reuse);
        }
        self.socket_of_mut(fd)?.reuse = reuse;
        self.touch();
        Ok(())
    }

    /// 記述子 `fd` の `AF_INET` のソケットを作った利用者を覚える。
    pub(crate) fn own_internet(&mut self, fd: i32, user: u32) -> Answer<()> {
        if let Target::Inet(id) = self.description(fd)?.target {
            self.owners.insert(id, user);
        }
        Ok(())
    }

    /// `AF_INET` の表に並ぶ行。待ち受け、接続の順で、閉じた後に残るものは最後。
    pub(crate) fn internet_rows(&self, transport: Transport) -> Vec<InternetRow> {
        let mut listening = Vec::new();
        let mut rows = Vec::new();
        for (&id, socket) in &self.internet {
            let user = self.owners.get(&id).copied().absent(Absent::NotFound, 0);
            // (受け付けを待つ側には、まだ inode が無い)
            let inode = if self.listeners.waiting(id) { 0 } else { pipe_number(id) };
            let local = self.internet_local(id);
            let row = InternetRow { local, remote: Endpoint::default(), state: InternetState::Listening, received: 0, user, inode, dropped: 0, remaining: 0 };
            match (transport, socket.kind) {
                (Transport::Datagram, SocketKind::Datagram) if local.port != 0 => {
                    let peer = self.datagrams.peer(id);
                    let (held, dropped) = self.datagrams.usage(id);
                    let state = if peer.is_some() { InternetState::Established } else { InternetState::Closed };
                    rows.push(InternetRow { remote: peer.absent(Absent::Unset, Endpoint::default()), state, received: held, dropped, ..row });
                }
                (Transport::Stream, SocketKind::Stream) if self.listeners.listening(id) => listening.push(InternetRow { received: self.listeners.queued(id), ..row }),
                (Transport::Stream, SocketKind::Stream) => {
                    if let Some((phase, received)) = self.streams.listed(id)
                        && let Some(remote) = self.internet_remote(id)
                    {
                        let state = match phase {
                            Phase::Established => InternetState::Established,
                            Phase::FinWait2 => InternetState::FinWait2,
                            Phase::CloseWait => InternetState::CloseWait,
                        };
                        rows.push(InternetRow { remote, state, received, ..row });
                    } else if let Some(Attempt::Waiting { to, .. } | Attempt::Dialing { to, .. }) = self.attempts.of(id) {
                        rows.push(InternetRow { remote: to, state: InternetState::SynSent, ..row });
                    }
                }
                (Transport::Datagram | Transport::Stream, SocketKind::Datagram | SocketKind::Stream | SocketKind::Packet) => {}
            }
        }
        listening.append(&mut rows);
        if transport == Transport::Stream {
            for Lingering { local, remote, both, seconds } in self.ports.lingering() {
                let state = if both { InternetState::TimeWait } else { InternetState::FinWait2 };
                listening.push(InternetRow { local, remote, state, received: 0, user: 0, inode: 0, dropped: 0, remaining: seconds });
            }
        }
        listening
    }

    pub(crate) const fn datagrams(&self) -> &Datagrams {
        &self.datagrams
    }

    pub(crate) const fn datagrams_mut(&mut self) -> &mut Datagrams {
        &mut self.datagrams
    }

    /// `AF_INET` のソケット `id` の種類。
    pub(crate) fn internet_kind(&self, id: u64) -> Answer<SocketKind> {
        self.internet.get(&id).map(|socket| socket.kind).ok_or(Failure::Broken("ソケットが無い"))
    }

    pub(crate) const fn attempts(&self) -> &Attempts {
        &self.attempts
    }

    pub(crate) const fn attempts_mut(&mut self) -> &mut Attempts {
        &mut self.attempts
    }

    /// 待ち受け `server` の列の空きを待つ接続があれば、空いた分をつなぐ。
    pub(super) fn admit(&mut self, server: u64) -> Answer<()> {
        if let Some((client, to)) = self.attempts.waiting_for(server)
            && self.internet_queue(client, server, to)?
        {
            self.attempts.set(client, Attempt::Connected);
        }
        Ok(())
    }

    /// ソケットの、まだ知らせていない失敗 (`SO_ERROR`)。知らせたことにする。
    pub(crate) fn fault(&mut self, fd: i32) -> Answer<Option<Refusal>> {
        match self.description(fd)?.target {
            Target::Inet(id) if let Some(why) = self.attempts.tell(id) => Ok(Some(crate::internet::unreached(why))),
            Target::Inet(id) if let Some(why) = self.datagrams.fault(id) => Ok(Some(crate::internet::unreached(why))),
            Target::Inet(id) => Ok(self.streams.fault(id).map(|trouble| if trouble == sake_net_core::local::Trouble::NoReader { Refusal::NoReader } else { Refusal::ConnectionReset })),
            Target::Socket(id) => Ok(self.pairs.fault(id).then_some(Refusal::ConnectionReset)),
            Target::Route(_) => Ok(None),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Outside(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Terminal { .. } => Err(Refusal::NotSocket.into()),
        }
    }
}
