//! 待ち受けと接続。

use sake_net_core::inet::{ANY, Endpoint, Transport};
use sake_net_core::inet::attempts::{Attempt, Unreached};
use sake_net_core::local::Shut;

use crate::{Answer, Files, Manner, Refusal, SocketKind};
use crate::store::Store;
use crate::table::Status;

use super::{taken, unreached};

impl<S: Store> Files<S> {
    /// 待ち受けを始める (`listen`)。
    ///
    /// # 契約
    /// - 拒む: `AF_INET` のソケットでなければ `Refusal::NotSocket`、つながっていれば `Refusal::Invalid`
    /// - 後: 番地が無ければ空いた port を持つ @test(sake-files internet::tests::a_connection_is_accepted_and_carries_bytes)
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
    /// - 失敗: 変えうる self.table — 空いた port を持ったまま断るか、後で知らせる成り行きを残す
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
        let from = self.table.ports().endpoint(id);
        let listener = self.table.ports().listener(Transport::Stream, to).map(|first| self.table.ports().spread(first, from, |_| true));
        let attempt = match listener {
            None => Attempt::Failed { why: Unreached::Refused, told: false },
            Some(server) if self.table.internet_queue(id, server, to)? => Attempt::Connected,
            Some(server) => Attempt::Waiting { server, to },
        };
        // (断られても、つないだ側の見張りは起きる。つながった時は列に入れる所で起こす)
        if matches!(attempt, Attempt::Failed { .. }) {
            self.table.stir(id, u32::MAX);
            self.table.alert_refused(id);
        }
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
    pub fn internet_halves(&self, fd: i32) -> Answer<Shut> {
        let id = self.internet_number(fd)?;
        if matches!(self.table.attempts().of(id), Some(Attempt::Failed { .. })) {
            return Ok(Shut { read: true, write: true });
        }
        Ok(if self.table.internet_kind(id)? == SocketKind::Datagram { self.table.datagrams().shut(id) } else { self.table.streams().halves(id) })
    }
}
