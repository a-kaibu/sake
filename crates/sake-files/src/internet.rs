//! `AF_INET` の流れのソケットの操作。番地と port の表と流れの状態は `sake_net_core::inet` が持つ。

use sake_net_core::inet::attempts::{Attempt, Unreached};
use sake_net_core::inet::{ANY, Claim, Endpoint, InternetRow, Right, Taken, Transport};
use sake_net_core::local::Shut;

use crate::route::RouteKind;
use crate::store::Store;
use crate::table::{Status, Target};
use crate::{Answer, Case, Failure, Files, Refusal, SocketKind, Manner};

/// 届かなかったわけに当たる断り方。
pub(crate) const fn unreached(why: Unreached) -> Refusal {
    match why {
        Unreached::Refused => Refusal::ConnectionRefused,
        Unreached::Network => Refusal::NetworkUnreachable,
        Unreached::Host => Refusal::HostUnreachable,
        Unreached::TimedOut => Refusal::TimedOut,
    }
}

/// ソケットの家族。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// `AF_UNIX`。
    Local,
    /// `AF_INET`。
    Internet,
    /// OS への問い合わせ (`AF_NETLINK`)。
    Route(RouteKind),
}

/// ソケットの種類と、待ち受けているか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    /// 家族。
    pub family: Family,
    /// 流れか伝文か。
    pub kind: SocketKind,
    /// 待ち受けているか。
    pub listening: bool,
    /// 番地の使い回しを頼んでいるか (`SO_REUSEADDR`)。
    pub reuse: bool,
    /// 届かなかった知らせをいつも受けるか (`IP_RECVERR`)。
    pub reports: bool,
}

/// port を持てない理由の、OS の断り方。
const fn taken(taken: Taken) -> Failure {
    Failure::Refused(match taken {
        Taken::InUse => Refusal::AddressInUse,
        Taken::NotHere => Refusal::AddressNotAvailable,
        Taken::Denied => Refusal::Denied,
        Taken::Bound => Refusal::Invalid,
    })
}

impl<S: Store> Files<S> {
    /// `AF_INET` の流れのソケットを、空いている記述子に開く。
    ///
    /// # 契約
    /// - 拒む: 記述子が空いていなければ `Refusal::TooManyOpen`
    /// - 後: 番地を持たないソケット @test(processes_behave_like_linux)
    /// - 変える: self.table
    ///
    /// 篩型で絞らない: 引数はどの値でも
    pub fn internet_socket(&mut self, status: Status, close_on_exec: bool) -> Answer<i32> {
        let fd = self.table.internet_socket(SocketKind::Stream, status, close_on_exec)?;
        self.table.own_internet(fd, self.own.identity.user)?;
        Ok(fd)
    }

    /// 記述子が `AF_INET` のソケットなら、その番地と port (持っていなければ 0.0.0.0:0)。
    #[must_use]
    pub fn internet_endpoint(&self, fd: i32) -> Option<Endpoint> {
        match self.table.description(fd).ok()?.target {
            Target::Inet(id) => Some(self.table.internet_local(id)),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Socket(_) | Target::Route(_) | Target::Outside(_) => None,
        }
    }

    /// `AF_INET` の伝文のソケットを、空いている記述子に開く。
    ///
    /// # 契約
    /// - 拒む: 空いた記述子が無ければ `Refusal::TooManyOpen`
    /// - 後: 番地の無いソケット @test(sake-files datagram::tests::datagrams_reach_the_bound_socket)
    /// - 変える: self.table
    ///
    /// 篩型で絞らない: 数を受け取らない
    pub fn datagram_socket(&mut self, status: Status, close_on_exec: bool) -> Answer<i32> {
        let fd = self.table.internet_socket(SocketKind::Datagram, status, close_on_exec)?;
        self.table.own_internet(fd, self.own.identity.user)?;
        Ok(fd)
    }

    /// `AF_INET` のソケットに番地と port を持たせる (`bind`)。
    ///
    /// # 契約
    /// - 拒む: `AF_INET` のソケットでなければ `Refusal::NotSocket`、機械の番地でなければ `Refusal::AddressNotAvailable`、
    ///   特権なく 1024 未満なら `Refusal::Denied`、持っていれば `Refusal::Invalid`、使われていれば `Refusal::AddressInUse`
    /// - 後: port が 0 なら空いた port を持つ @test(processes_behave_like_linux)
    /// - 変える: self.table
    ///
    /// 篩型で絞らない: 番地はどの値でも (ゲストが決める)
    pub fn internet_bind(&mut self, fd: i32, wanted: Endpoint) -> Answer<()> {
        let Target::Inet(id) = self.table.description(fd)?.target else { return Err(Refusal::NotSocket.into()) };
        let right = if self.own.identity.user == 0 { Right::Privileged } else { Right::Ordinary };
        let claim = Claim { transport: self.transport(id)?, wanted, reuse: self.table.reuse(fd)? };
        self.table.ports_mut().bind(id, claim, right).map_err(taken)
    }

    fn transport(&self, id: u64) -> Answer<Transport> {
        Ok(if self.table.internet_kind(id)? == SocketKind::Datagram { Transport::Datagram } else { Transport::Stream })
    }

    pub(crate) fn internet_number(&self, fd: i32) -> Answer<u64> {
        match self.table.description(fd)?.target {
            Target::Inet(id) => Ok(id),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Socket(_) | Target::Route(_) | Target::Outside(_) => Err(Refusal::NotSocket.into()),
        }
    }

    /// 流れのソケットの番号。伝文のソケットは流れの操作を持たない (`EOPNOTSUPP`)。
    fn internet_stream(&self, fd: i32) -> Answer<u64> {
        let id = self.internet_number(fd)?;
        if self.table.internet_kind(id)? == SocketKind::Datagram { Err(Refusal::NotSupported.into()) } else { Ok(id) }
    }

    /// 番地を持たないソケットに、空いた port を持たせる。
    pub(crate) fn internet_settle(&mut self, id: u64) -> Answer<()> {
        if self.table.ports().endpoint(id).port != 0 {
            return Ok(());
        }
        let claim = Claim { transport: self.transport(id)?, wanted: Endpoint { address: ANY, port: 0 }, reuse: false };
        self.table.ports_mut().bind(id, claim, Right::Ordinary).map_err(taken)?;
        self.table.datagrams_mut().choose(id);
        Ok(())
    }

    /// つながっていないソケット `id` の送り受けが、接続の成り行きで決まるなら、それを断り方にする。
    fn internet_unjoined(&mut self, id: u64) -> Answer<()> {
        if let Some(why) = self.table.attempts_mut().tell(id) {
            return Err(unreached(why).into());
        }
        match self.table.attempts().of(id) {
            Some(Attempt::Waiting { .. } | Attempt::Dialing { .. }) => Err(Refusal::WouldBlock.into()),
            Some(Attempt::Connected | Attempt::Failed { .. }) | None => Ok(()),
        }
    }

    /// 待ち受けを始める (`listen`)。
    ///
    /// # 契約
    /// - 拒む: `AF_INET` のソケットでなければ `Refusal::NotSocket`、つながっていれば `Refusal::Invalid`
    /// - 後: 番地が無ければ空いた port を持つ @test(sake-files internet::tests::a_connection_is_accepted_and_carries_bytes)
    /// - 変える: self.table
    ///
    /// 篩型で絞らない: 引数はどの値でも
    pub fn internet_listen(&mut self, fd: i32, backlog: u32) -> Answer<()> {
        let id = self.internet_stream(fd)?;
        if self.table.streams().holds(id) {
            return Err(Refusal::Invalid.into());
        }
        if self.table.attempts().of(id).is_some() {
            return Err(Refusal::Invalid.into());
        }
        self.internet_settle(id)?;
        self.table.ports_mut().listening(id).map_err(taken)?;
        self.table.listen(id, backlog);
        Ok(())
    }

    /// ループバックの `to` で待ち受けるソケットにつなぐ (`connect`)。0.0.0.0 は 127.0.0.1。
    /// 待たない記述子は、すぐ戻って結果を次の呼び出しで知らせる。
    ///
    /// # 契約
    /// - 拒む: つながっているか待ち受けていれば `Refusal::AlreadyConnected`、ループバックの外は
    ///   ホストが外へのつなぎを引き受けていなければ `Refusal::NetworkUnreachable` (引き受けていれば [`Outbound::dials`](crate::Outbound::dials)
    ///   に並び、返事までは待つ接続と同じ)、待ち受けが無ければ `Refusal::ConnectionRefused`、待つ記述子で列が一杯なら
    ///   `Refusal::WouldBlock`。待たない記述子は `Refusal::InProgress`、その途中は `Refusal::AlreadyInProgress`、
    ///   失敗を知らせ終えた後は `Refusal::ConnectionAborted`
    /// - 後: 受け付けを待つ接続ができる @test(sake-files internet::tests::a_connection_is_accepted_and_carries_bytes)
    /// - 変える: self.table
    /// - 失敗: 変えうる self.table — 空いた port を持ったまま断るか、後で知らせる成り行きを残す
    ///
    /// 篩型で絞らない: 番地はどの値でも (ゲストが決める)
    pub fn internet_connect(&mut self, fd: i32, to: Endpoint) -> Answer<()> {
        let id = self.internet_number(fd)?;
        let nonblocking = self.table.description(fd)?.opened.status.has(Status::NONBLOCK);
        if let Some(attempt) = self.table.attempts().of(id) {
            if matches!(attempt, Attempt::Waiting { .. } | Attempt::Dialing { .. }) {
                return Err(if nonblocking { Refusal::AlreadyInProgress } else { Refusal::WouldBlock }.into());
            }
            // (XNU は、断られた後の二度目の connect にも、後の呼び出しにも、つながっていると答える)
            if self.rules.manner == Manner::Xnu && matches!(attempt, Attempt::Failed { told: true, .. }) {
                return Err(Refusal::AlreadyConnected.into());
            }
            self.table.attempts_mut().forget(id);
            return match attempt {
                Attempt::Failed { why, told: false } => {
                    // (待つ connect は外の失敗をここで知らせる。XNU は知らせた後も覚えている)
                    if !nonblocking && self.rules.manner == Manner::Xnu {
                        self.table.attempts_mut().set(id, Attempt::Failed { why, told: true });
                    }
                    Err(unreached(why).into())
                }
                Attempt::Failed { told: true, .. } => Err(Refusal::ConnectionAborted.into()),
                Attempt::Connected | Attempt::Waiting { .. } | Attempt::Dialing { .. } => Ok(()),
            };
        }
        if self.table.streams().holds(id) || self.table.listening(id) {
            return Err(Refusal::AlreadyConnected.into());
        }
        let to = if to.address == ANY { Endpoint { address: [127, 0, 0, 1], ..to } } else { to };
        let [first, ..] = to.address;
        if first != 127 {
            if !self.table.networked() {
                return Err(Refusal::NetworkUnreachable.into());
            }
            self.internet_settle(id)?;
            self.table.attempts_mut().set(id, Attempt::Dialing { to, asked: false });
            return Err(if nonblocking { Refusal::InProgress } else { Refusal::WouldBlock }.into());
        }
        self.internet_settle(id)?;
        let attempt = match self.table.ports().listener(Transport::Stream, to) {
            None => Attempt::Failed { why: Unreached::Refused, told: false },
            Some(server) if self.table.internet_queue(id, server, to)? => Attempt::Connected,
            Some(server) => Attempt::Waiting { server, to },
        };
        if nonblocking {
            self.table.attempts_mut().set(id, attempt);
            return Err(Refusal::InProgress.into());
        }
        match attempt {
            Attempt::Connected => Ok(()),
            Attempt::Failed { why, .. } => {
                if self.rules.manner == Manner::Xnu {
                    self.table.attempts_mut().set(id, Attempt::Failed { why, told: true });
                }
                Err(unreached(why).into())
            }
            Attempt::Waiting { .. } | Attempt::Dialing { .. } => Err(Refusal::WouldBlock.into()),
        }
    }

    /// この流れのソケットの相手が機械の外にあり (返事を待つつなぎも)、呼ぶ側の働きで進みうるか。
    ///
    /// # 契約
    /// - 拒む: 流れのソケットでなければ `Refusal::NotSocket` か `Refusal::NotSupported`
    /// - 後: 外の相手なら真、ループバックと未接続は偽 @test(sake-files remote::tests::a_dial_is_answered_and_carries_bytes)
    ///
    /// 篩型で絞らない: 番号はどの値でも
    pub fn internet_outside(&self, fd: i32) -> Answer<bool> {
        let id = self.internet_number(fd)?;
        let linked = self.table.internet_remote(id).is_some_and(|to| {
            let [first, ..] = to.address;
            first != 127
        });
        Ok(linked || matches!(self.table.attempts().of(id), Some(Attempt::Dialing { .. })))
    }

    /// インターネットのソケットの、もう進まない向き。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、インターネットのソケットでなければ `Refusal::NotSocket` か `Refusal::NotSupported`
    /// - 後: 断られた接続は両方、繋いでいない流れはどちらでもない @test(sake-files internet::tests::halves_follow_shutdown_on_both_ends)
    ///
    /// 篩型で絞らない: 番号はどの値でも
    pub fn internet_halves(&self, fd: i32) -> Answer<Shut> {
        let id = self.internet_number(fd)?;
        if matches!(self.table.attempts().of(id), Some(Attempt::Failed { .. })) {
            return Ok(Shut { read: true, write: true });
        }
        Ok(if self.table.internet_kind(id)? == SocketKind::Datagram { self.table.datagrams().shut(id) } else { self.table.streams().halves(id) })
    }

    /// ソケットの、まだ知らせていない失敗 (`SO_ERROR`)。知らせたことにする。
    ///
    /// # 契約
    /// - 拒む: ソケットでなければ `Refusal::NotSocket`
    /// - 後: 同じ失敗は二度返さない @test(sake-files internet::tests::a_nonblocking_connection_reports_later)
    /// - 変える: self.table
    ///
    /// 篩型で絞らない: 番号はどの値でも
    pub fn socket_fault(&mut self, fd: i32) -> Answer<Option<Refusal>> {
        self.table.fault(fd)
    }

    /// 番地の使い回しの頼み (`SO_REUSEADDR`) を変える。
    ///
    /// # 契約
    /// - 拒む: ソケットでなければ `Refusal::NotSocket`
    /// - 後: 重なる番地と port は、双方が頼んでいて待ち受けていなければ持てる @test(sake-files internet::tests::a_closed_server_port_stays_for_a_minute)
    /// - 変える: self.table
    ///
    /// 篩型で絞らない: 番号はどの値でも
    pub fn set_reuse(&mut self, fd: i32, reuse: bool) -> Answer<()> {
        self.table.set_reuse(fd, reuse)
    }

    /// `AF_INET` の表に並ぶソケット。
    ///
    /// # 契約
    /// - 後: 持ち主の利用者と inode 番号を持つ @test(sake-files internet::tests::a_closed_server_port_stays_for_a_minute)
    ///
    /// 篩型で絞らない: どの値でも
    #[must_use]
    pub fn internet_rows(&self, transport: Transport) -> Vec<InternetRow> {
        self.table.internet_rows(transport)
    }

    /// ソケットの種類と、待ち受けているか (`getsockopt`)。
    ///
    /// # 契約
    /// - 拒む: ソケットでなければ `Refusal::NotSocket`
    /// - 後: `AF_INET` のソケットは流れ @test(sake-files internet::tests::a_nonblocking_connection_reports_later)
    ///
    /// 篩型で絞らない: 番号はどの値でも
    pub fn socket_facts(&self, fd: i32) -> Answer<Facts> {
        match self.table.description(fd)?.target {
            Target::Inet(id) => Ok(Facts { family: Family::Internet, kind: self.table.internet_kind(id)?, listening: self.table.listening(id), reuse: self.table.reuse(fd)?, reports: self.table.reports(id) }),
            Target::Route(id) => Ok(Facts { family: Family::Route(self.table.route(id)?.kind), kind: SocketKind::Datagram, listening: false, reuse: false, reports: false }),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Socket(_) | Target::Outside(_) => {
                Ok(Facts { family: Family::Local, kind: self.socket_kind(fd)?, listening: self.listening(fd), reuse: self.table.reuse(fd)?, reports: false })
            }
        }
    }

    /// 届かなかった知らせを、相手を決めていなくても受けるかを変える (`IP_RECVERR`)。
    ///
    /// # 契約
    /// - 拒む: `AF_UNIX` なら `Refusal::NotSupported`、ソケットでなければ `Refusal::NotSocket`
    /// - 後: 受けるなら、相手を決めていない伝文のソケットにも届かなかったことが残る
    ///   @test(sake-files datagram::tests::reports_reach_an_unconnected_socket)
    /// - 変える: self.table
    ///
    /// 篩型で絞らない: 引数はどの値でも
    pub fn set_reports(&mut self, fd: i32, reports: bool) -> Answer<()> {
        self.table.set_reports(fd, reports)
    }

    /// 待っている接続を受け付ける (`accept`)。
    ///
    /// # 契約
    /// - 拒む: 待ち受けていなければ `Refusal::Invalid`、接続が無ければ `Refusal::WouldBlock`
    /// - 後: つながったソケットの記述子 @test(sake-files internet::tests::a_connection_is_accepted_and_carries_bytes)
    /// - 変える: self.table
    ///
    /// 篩型で絞らない: 引数はどの値でも
    pub fn internet_accept(&mut self, fd: i32, status: Status, close_on_exec: bool) -> Answer<i32> {
        let id = self.internet_stream(fd)?;
        if !self.table.listeners().listening(id) {
            return Err(Refusal::Invalid.into());
        }
        self.table.internet_accept(id, status, close_on_exec)?.ok_or(Failure::Refused(Refusal::WouldBlock))
    }

    /// 相手の番地 (`getpeername`)。
    ///
    /// # 契約
    /// - 拒む: つながっていないか、切れていれば `Refusal::NotConnected`
    /// - 後: 相手の番地 @test(sake-files internet::tests::a_connection_is_accepted_and_carries_bytes)
    ///
    /// 篩型で絞らない: 番号はどの値でも
    pub fn internet_peer(&self, fd: i32) -> Answer<Endpoint> {
        let id = self.internet_number(fd)?;
        if let Some(peer) = self.table.datagrams().peer(id) {
            // (port 0 の相手は、名乗らない)
            return if peer.port == 0 { Err(Refusal::NotConnected.into()) } else { Ok(peer) };
        }
        match self.table.internet_remote(id) {
            Some(remote) if self.table.streams().named(id) => Ok(remote),
            Some(_) | None => Err(Refusal::NotConnected.into()),
        }
    }

    /// つながった相手へ送り、入った長さを返す。
    ///
    /// # 契約
    /// - 拒む: つながっていないか送れなければ `Refusal::NoReader`、切断を知らせる一度は `Refusal::ConnectionReset`、
    ///   相手の列が一杯なら `Refusal::WouldBlock`
    /// - 後: 相手が読める @test(sake-files internet::tests::a_connection_is_accepted_and_carries_bytes)
    /// - 変える: self.table
    /// - 失敗: 変えうる self.table — 知らせた切断を忘れる
    ///
    /// 篩型で絞らない: 内容はどれでも
    pub fn internet_send(&mut self, fd: i32, data: &[u8]) -> Answer<usize> {
        let id = self.internet_number(fd)?;
        if !self.table.streams().holds(id) {
            self.internet_unjoined(id)?;
            // (XNU はつながっていない TCP の送りを ENOTCONN で断り、SIGPIPE を送らない)
            return Err(match self.rules.manner {
                Manner::Xnu => Refusal::NotConnected,
                Manner::Linux => Refusal::NoReader,
            }
            .into());
        }
        let sent = self.table.streams_mut().send(id, data)?;
        // (切れた相手は切断を返すので、相手の残りは消える)
        if let Some(peer) = self.table.streams().refused_by(id) {
            self.table.ports_mut().forget_remnant(peer);
        }
        Ok(sent)
    }

    /// 届いた内容を写す。`keep` なら読んだことにしない。
    ///
    /// # 契約
    /// - 拒む: つながっていなければ `Refusal::NotConnected`、何も無ければ `Refusal::WouldBlock`、切断を知らせる一度は
    ///   `Refusal::ConnectionReset`
    /// - 後: 写した長さ。終わりなら 0 @test(sake-files internet::tests::a_connection_is_accepted_and_carries_bytes)
    /// - 変える: self.table, out
    ///
    /// 篩型で絞らない: 長さはどの値でも
    pub fn internet_receive(&mut self, fd: i32, out: &mut [u8], keep: bool) -> Answer<usize> {
        let id = self.internet_number(fd)?;
        if !self.table.streams().holds(id) {
            self.internet_unjoined(id)?;
            // (断られた接続は、結果を受け取るまで終わりを読む)
            return if self.table.attempts().of(id).is_some() { Ok(0) } else { Err(Refusal::NotConnected.into()) };
        }
        Ok(if keep { self.table.streams().peek(id, out)? } else { self.table.streams_mut().take(id, out)? })
    }

    /// 向きを閉じる (`shutdown`)。
    ///
    /// # 契約
    /// - 拒む: 待ち受けていれば扱わない使い方、つながっていなければ `Refusal::NotConnected`
    /// - 後: 閉じた向き @test(sake-files internet::tests::a_connection_is_accepted_and_carries_bytes)
    /// - 変える: self.table
    ///
    /// 篩型で絞らない: 引数はどの値でも
    pub fn internet_shutdown(&mut self, fd: i32, shut: Shut) -> Answer<()> {
        let id = self.internet_number(fd)?;
        if self.table.listening(id) {
            return Err(Failure::Unmeasured(Case::InetOperation));
        }
        if !self.table.streams().holds(id) {
            return Err(Refusal::NotConnected.into());
        }
        self.table.streams_mut().shutdown(id, shut)?;
        if shut.write
            && let Some(peer) = self.table.streams().peer(id)
        {
            self.table.finish_arrived(peer);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
