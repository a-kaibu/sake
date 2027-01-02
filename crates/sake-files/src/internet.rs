//! `AF_INET` の流れのソケットの操作。番地と port の表と流れの状態は `sake_net_core::inet` が持つ。

mod connect;
mod stream;

use sake_net_core::inet::{ANY, Claim, Endpoint, Group, InternetRow, Right, Taken, Transport};
use sake_net_core::inet::attempts::{Attempt, Unreached};

use crate::{Answer, Failure, Files, Refusal, SocketKind};
use crate::route::RouteKind;
use crate::store::Store;
use crate::table::{Status, Target, TcpOptions};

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

/// 組に入るか抜けるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Joining {
    /// 入る。
    Join,
    /// 抜ける。
    Leave,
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
    /// port を分け合う組の頼み。
    pub group: Group,
    /// `SO_KEEPALIVE`。
    pub keepalive: bool,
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
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Socket(_) | Target::Route(_) | Target::Outside(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) | Target::Terminal { .. } => None,
        }
    }

    /// `AF_INET` の伝文のソケットを、空いている記述子に開く。
    ///
    /// # 契約
    /// - 拒む: 空いた記述子が無ければ `Refusal::TooManyOpen`
    /// - 後: 番地の無いソケット @test(sake-files datagram::tests::datagrams_reach_the_bound_socket)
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
    pub fn internet_bind(&mut self, fd: i32, wanted: Endpoint) -> Answer<()> {
        let Target::Inet(id) = self.table.description(fd)?.target else { return Err(Refusal::NotSocket.into()) };
        let right = if self.own.identity.user == 0 { Right::Privileged } else { Right::Ordinary };
        let claim = Claim { transport: self.transport(id)?, wanted, reuse: self.table.reuse(fd)?, group: self.table.group(fd)? };
        self.table.ports_mut().bind(id, claim, right).map_err(taken)
    }

    fn transport(&self, id: u64) -> Answer<Transport> {
        Ok(if self.table.internet_kind(id)? == SocketKind::Datagram { Transport::Datagram } else { Transport::Stream })
    }

    pub(crate) fn internet_number(&self, fd: i32) -> Answer<u64> {
        match self.table.description(fd)?.target {
            Target::Inet(id) => Ok(id),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Socket(_) | Target::Route(_) | Target::Outside(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) | Target::Terminal { .. } => Err(Refusal::NotSocket.into()),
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
        let claim = Claim { transport: self.transport(id)?, wanted: Endpoint { address: ANY, port: 0 }, reuse: false, group: Group::Alone };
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

    /// ソケットの、まだ知らせていない失敗 (`SO_ERROR`)。知らせたことにする。
    ///
    /// # 契約
    /// - 拒む: ソケットでなければ `Refusal::NotSocket`
    /// - 後: 同じ失敗は二度返さない @test(sake-files internet::tests::a_nonblocking_connection_reports_later)
    pub fn socket_fault(&mut self, fd: i32) -> Answer<Option<Refusal>> {
        self.table.fault(fd)
    }

    /// 番地の使い回しの頼み (`SO_REUSEADDR`) を変える。
    ///
    /// # 契約
    /// - 拒む: ソケットでなければ `Refusal::NotSocket`
    /// - 後: 重なる番地と port は、双方が頼んでいて待ち受けていなければ持てる @test(sake-files internet::tests::a_closed_server_port_stays_for_a_minute)
    pub fn set_reuse(&mut self, fd: i32, reuse: bool) -> Answer<()> {
        self.table.set_reuse(fd, reuse)
    }

    /// ソケット `fd` の、port を分け合う組の頼み (`SO_REUSEPORT`) を変える。
    ///
    /// # 契約
    /// - 拒む: ソケットでなければ `Refusal::NotSocket`
    /// - 後: 同じ利用者の組の者どうしは、待ち受けていても同じ番地と port を持てる @test(sake-linux::native processes_behave_like_linux)
    pub fn set_port_group(&mut self, fd: i32, joining: Joining) -> Answer<()> {
        self.table.set_group(fd, joining)
    }

    /// ソケット `fd` の、相手の確かめの頼み (`SO_KEEPALIVE`) を変える。
    ///
    /// # 契約
    /// - 拒む: ソケットでなければ `Refusal::NotSocket`
    /// - 後: [`Files::socket_facts`] の `keepalive` は頼んだ値 @test(processes_behave_like_linux)
    pub fn set_keepalive(&mut self, fd: i32, keepalive: bool) -> Answer<()> {
        self.table.set_keepalive(fd, keepalive)
    }

    /// ソケット `fd` の TCP の設定。
    ///
    /// # 契約
    /// - 拒む: ソケットでなければ `Refusal::NotSocket`
    /// - 後: 頼んだ値。受け付けた側は、待ち受ける側の、つないだ時の値 @test(sake-linux::native processes_behave_like_linux)
    pub fn tcp_options(&self, fd: i32) -> Answer<TcpOptions> {
        self.table.tcp_options(fd)
    }

    /// ソケット `fd` の TCP の設定を変える。
    ///
    /// # 契約
    /// - 拒む: ソケットでなければ `Refusal::NotSocket`
    /// - 後: [`Files::tcp_options`] は `options` @test(sake-linux::native processes_behave_like_linux)
    pub fn set_tcp_options(&mut self, fd: i32, options: TcpOptions) -> Answer<()> {
        self.table.set_tcp_options(fd, options)
    }

    /// `AF_INET` の表に並ぶソケット。
    ///
    /// # 契約
    /// - 後: 持ち主の利用者と inode 番号を持つ @test(sake-files internet::tests::a_closed_server_port_stays_for_a_minute)
    #[must_use]
    pub fn internet_rows(&self, transport: Transport) -> Vec<InternetRow> {
        self.table.internet_rows(transport)
    }

    /// ソケットの種類と、待ち受けているか (`getsockopt`)。
    ///
    /// # 契約
    /// - 拒む: ソケットでなければ `Refusal::NotSocket`
    /// - 後: `AF_INET` のソケットは流れ @test(sake-files internet::tests::a_nonblocking_connection_reports_later)
    pub fn socket_facts(&self, fd: i32) -> Answer<Facts> {
        match self.table.description(fd)?.target {
            Target::Inet(id) => Ok(Facts { family: Family::Internet, kind: self.table.internet_kind(id)?, listening: self.table.listening(id), reuse: self.table.reuse(fd)?, group: self.table.group(fd)?, keepalive: self.table.keepalive(fd)?, reports: self.table.reports(id) }),
            Target::Route(id) => Ok(Facts { family: Family::Route(self.table.route(id)?.kind), kind: SocketKind::Datagram, listening: false, reuse: false, group: self.table.group(fd)?, keepalive: self.table.keepalive(fd)?, reports: false }),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Socket(_) | Target::Outside(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) | Target::Terminal { .. } => {
                Ok(Facts { family: Family::Local, kind: self.socket_kind(fd)?, listening: self.listening(fd), reuse: self.table.reuse(fd)?, group: self.table.group(fd)?, keepalive: self.table.keepalive(fd)?, reports: false })
            }
        }
    }

    /// 届かなかった知らせを、相手を決めていなくても受けるかを変える (`IP_RECVERR`)。
    ///
    /// # 契約
    /// - 拒む: `AF_UNIX` なら `Refusal::NotSupported`、ソケットでなければ `Refusal::NotSocket`
    /// - 後: 受けるなら、相手を決めていない伝文のソケットにも届かなかったことが残る
    ///   @test(sake-files datagram::tests::reports_reach_an_unconnected_socket)
    pub fn set_reports(&mut self, fd: i32, reports: bool) -> Answer<()> {
        self.table.set_reports(fd, reports)
    }

}

#[cfg(test)]
mod tests;
