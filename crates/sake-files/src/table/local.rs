//! ローカルのソケットの名前と、組。

use crate::terminal::Waking;
use sake_net_core::local::{Arrival, Ends, Mail, Pairs, Peering, Shut, SocketLink};
use sake_num::{Absent, OrAbsent as _};

use crate::{Answer, Failure, Refusal};
use crate::shown::{pipe_number, Shown, SocketKind, SocketRow};
use crate::tree::NodeId;

use super::{Opened, READABLE_NOW, Table, Target};
use super::kinds::{ANY_NAMES, Bound, Claim, Credentials, Socket};
use super::status::{Access, Status};

impl Table {
    /// つながった流れか伝文のソケットの組を、空いている二つの記述子に開く。
    #[flux_rs::spec(fn(&mut Self, SocketKind, Status, bool, Credentials) -> Result<(i32, i32), Failure>)]
    pub(crate) fn socket_pair(&mut self, kind: SocketKind, status: Status, close_on_exec: bool, maker: Credentials) -> Answer<(i32, i32)> {
        let (first, second) = self.free_pair()?;
        self.socket(kind, status, close_on_exec)?;
        self.socket(kind, status, close_on_exec)?;
        let (Target::Socket(one), Target::Socket(other)) = (self.description(first)?.target, self.description(second)?.target) else {
            return Err(Failure::Broken("作った組がソケットでない"));
        };
        if kind == SocketKind::Datagram {
            self.mail.connect(Peering { from: one, to: other })?;
            self.mail.connect(Peering { from: other, to: one })?;
        } else {
            self.pairs.join(Ends { first: one, second: other }, Shut::default());
        }
        // (どちらの端の相手も、組を作ったプロセス)
        for end in [one, other] {
            self.socket_mut(end)?.peer = Some(maker);
        }
        Ok((first, second))
    }

    /// 次に開く二つの記述子の番号。
    pub(crate) fn free_pair(&self) -> Answer<(i32, i32)> {
        let first = self.lowest(0)?;
        Ok((first, self.lowest(first.saturating_add(1))?))
    }

    /// 組のソケットを指す記述子なら、ソケットの番号。
    pub(crate) fn paired(&self, fd: i32) -> Option<u64> {
        match self.description(fd).ok()?.target {
            Target::Socket(id) if self.pairs.holds(id) => Some(id),
            Target::Socket(_) | Target::Inet(_) | Target::Route(_) | Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Outside(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) | Target::Terminal { .. } => None,
        }
    }

    /// ソケット `id` の名前。
    pub(crate) fn bound(&self, id: u64) -> Option<&Bound> {
        self.bound.get(&id)
    }

    /// ソケット `id` に名前を付ける。
    pub(crate) fn name(&mut self, id: u64, bound: Bound) {
        self.bound.insert(id, bound);
    }

    /// 節 `node` を名前にするソケット。
    pub(crate) fn at(&self, node: NodeId) -> Option<u64> {
        self.bound.iter().find(|(_, bound)| bound.claim == Claim::Node(node)).map(|(id, _)| *id)
    }

    /// ファイルの無い名前 `path` を持つ、種類 `kind` のソケット。
    pub(crate) fn named(&self, path: &[u8], kind: SocketKind) -> Answer<Option<u64>> {
        for (id, bound) in &self.bound {
            if bound.claim == Claim::Abstract && bound.path == path && self.socket_state(*id)?.kind == kind {
                return Ok(Some(*id));
            }
        }
        Ok(None)
    }

    /// 使っていない、選んだ名前 (始めの 0 と 16 進の 5 桁)。
    #[flux_rs::spec(fn(&mut Self, SocketKind) -> Result<Vec<u8>, Failure>)]
    pub(crate) fn unused_name(&mut self, kind: SocketKind) -> Answer<Vec<u8>> {
        for _ in 0..ANY_NAMES {
            let number = self.names % ANY_NAMES;
            self.names = self.names.wrapping_add(1);
            let mut path = vec![0];
            path.extend_from_slice(format!("{number:05x}").as_bytes());
            if self.named(&path, kind)?.is_none() {
                return Ok(path);
            }
        }
        Err(Failure::Refused(Refusal::NoSpace))
    }

    /// ソケット `id` の相手の名前。つながったことが無ければ `None`。
    pub(crate) fn peer_name(&self, id: u64) -> Option<Vec<u8>> {
        let live = |peer| self.bound.get(&peer).map(|bound| bound.path.clone());
        if !self.mail.holds(id) {
            return self.pairs.peer_name(id, live);
        }
        let peer = self.mail.peer(id)?;
        if self.sockets.contains_key(&peer) { Some(live(peer).absent(Absent::NotFound, Vec::new())) } else { self.mail.gone(id) }
    }

    /// 放す節を取り出す。
    pub(crate) fn take_released(&mut self) -> Vec<NodeId> {
        std::mem::take(&mut self.released)
    }

    /// 待ち受けているソケットか。
    pub(crate) fn listening(&self, id: u64) -> bool {
        self.listeners.listening(id)
    }

    /// 待ち受けを始めるか、待てる数を変える。
    pub(crate) fn listen(&mut self, id: u64, backlog: u32) {
        self.listeners.listen(id, backlog);
        self.touch();
    }

    /// `client` を、待ち受ける `server` の列につなぐ。列が一杯なら `false`。
    pub(crate) fn queue(&mut self, client: u64, server: u64, caller: Credentials) -> Answer<bool> {
        let listener = self.socket_state(server)?;
        let kind = listener.kind;
        if self.listeners.full(server)? {
            return Ok(false);
        }
        let end = self.fresh()?;
        // (受け付ける側の相手はつないだプロセス、つないだ側の相手は待ち受けたプロセス)
        self.sockets.insert(end, Socket { peer: Some(caller), ..Socket::new(kind) });
        self.socket_mut(client)?.peer = listener.peer;
        let path = self.bound.get(&server).ok_or(Failure::Broken("待ち受けに名前が無い"))?.path.clone();
        self.bound.insert(end, Bound { path, claim: Claim::Inherited });
        let shut = self.socket_state(client)?.shut;
        self.pairs.join(Ends { first: client, second: end }, shut);
        self.listeners.push(Arrival { server, end })?;
        self.stir(server, READABLE_NOW);
        self.alert_socket(server, Waking::Input);
        self.touch();
        Ok(true)
    }

    /// 待っている接続を一つ取り出して、空いている記述子に開く。無ければ `None`。
    pub(crate) fn accept(&mut self, server: u64, status: Status, close_on_exec: bool) -> Answer<Option<i32>> {
        let fd = self.lowest(0)?;
        let Some(end) = self.listeners.pop(server)? else { return Ok(None) };
        self.open(fd, Target::Socket(end), Opened { access: Access::ReadWrite, status, written: false, kept: 0 }, close_on_exec)?;
        Ok(Some(fd))
    }

    /// 受け付けを待つ接続があるか。
    pub(crate) fn has_pending(&self, id: u64) -> bool {
        self.listeners.has_pending(id)
    }

    /// つながった組。
    pub(crate) const fn mail(&self) -> &Mail {
        &self.mail
    }

    pub(crate) const fn mail_mut(&mut self) -> &mut Mail {
        &mut self.mail
    }

    /// `/proc/net/unix` のつながり。
    pub(super) fn link(&self, id: u64) -> SocketLink {
        match self.mail.referred(id) {
            Some((referrers, established)) => SocketLink::Message { referrers, established },
            None => self.pairs.link(id),
        }
    }

    pub(crate) const fn pairs(&self) -> &Pairs {
        &self.pairs
    }

    /// つながった組を変えるために借りる。
    pub(crate) const fn pairs_mut(&mut self) -> &mut Pairs {
        &mut self.pairs
    }

    /// 開いているソケットの種類と inode 番号とつながり。作った順。
    pub(crate) fn sockets(&self) -> Vec<SocketRow> {
        let mut list = Vec::with_capacity(self.sockets.len());
        for (id, socket) in &self.sockets {
            // (受け付けを待つ側には、まだ inode が無い)
            let inode = if self.listeners.waiting(*id) { 0 } else { pipe_number(*id) };
            list.push(SocketRow { kind: socket.kind, inode, listening: self.listeners.listening(*id), link: self.link(*id), name: self.bound.get(id).map(|bound| bound.path.clone()).absent(Absent::Unset, Vec::new()) });
        }
        list
    }

    /// ソケット `id`。
    pub(crate) fn socket_state(&self, id: u64) -> Answer<Socket> {
        self.sockets.get(&id).or_else(|| self.internet.get(&id)).or_else(|| self.routes.get(&id).map(|route| &route.socket)).copied().ok_or(Failure::Broken("ソケットが無い"))
    }

    /// ソケット `id` を変えるために借りる。
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<&mut Socket, Failure>)]
    pub(crate) fn socket_mut(&mut self, id: u64) -> Answer<&mut Socket> {
        self.sockets.get_mut(&id).or_else(|| self.internet.get_mut(&id)).or_else(|| self.routes.get_mut(&id).map(|route| &mut route.socket)).ok_or(Failure::Broken("ソケットが無い"))
    }

    /// ソケット `id` の `stat`。
    pub(crate) fn socket_shown(&self, id: u64) -> Answer<Shown> {
        let socket = self.socket_state(id)?;
        Ok(Shown::Socket { number: id, mode: socket.mode, times: socket.times })
    }
}
