//! ソケットの名前: `bind` で付ける名前と、名前の指す相手。

use sake_num::{Absent, OrAbsent as _};

use sake_net_core::inet::{Endpoint, Right, Taken, Transport};
use sake_net_core::local::{Peering, Route, Shut, Taking};

use crate::path::{Path, Special};
use crate::shown::SocketKind;
use crate::table::{Bound, Claim, Status, Target};
use crate::{Answer, Case, Failure, Files, Manner, Refusal};

/// `bind` に渡す名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SocketName<'a> {
    /// ファイルの名前。
    File(&'a [u8]),
    /// ファイルの無い名前 (先頭の 0 を除く)。
    Abstract(&'a [u8]),
    /// 使っていない名前を選ぶ。
    Any,
}

/// 伝文の受け方。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reception {
    /// 列に残す。
    pub keep: bool,
    /// この呼び出しは待たない。
    pub dontwait: bool,
}

/// 受けた伝文。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Datagram {
    /// 写した長さ。
    pub copied: usize,
    /// 伝文の全体の長さ。
    pub full: usize,
    /// 送り手の名前。無ければ空。
    pub from: Vec<u8>,
}

/// 作るソケットの節の権限 (umask を外す)。
const NODE_MODE: u16 = 0o777;

impl<S: crate::store::Store> Files<S> {
    fn socket_number(&self, fd: i32) -> Answer<u64> {
        match self.table.description(fd)?.target {
            Target::Socket(id) => Ok(id),
            Target::Inet(_) => Err(Failure::Unmeasured(Case::InetOperation)),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Outside(_) => Err(Refusal::NotSocket.into()),
        }
    }

    /// ソケットに名前を付ける (`bind`)。
    ///
    /// # 契約
    /// - 拒む: ソケットでなければ `Refusal::NotSocket`、名前が使われていれば `Refusal::AddressInUse`、名前が付いていれば
    ///   `Refusal::Invalid`、ファイルの名前を置けなければその理由
    /// - 後: ファイルの名前ならソケットの節を作る。名前の無い名前を選ぶときは、名前があればそのまま
    ///   @test(processes_behave_like_linux)
    /// - 変える: self.table, self.tree
    /// - 失敗: 変えうる self.tree — 名前が付いているソケットにファイルの名前を付けると、節を作って消す (Linux と同じ)
    ///
    /// 篩型で絞らない: 番号と名前はどの値でも
    pub fn bind(&mut self, fd: i32, name: SocketName<'_>) -> Answer<()> {
        let id = self.socket_number(fd)?;
        self.bind_socket(id, name)
    }

    /// ソケット `id` に名前を付ける。
    pub(crate) fn bind_socket(&mut self, id: u64, name: SocketName<'_>) -> Answer<()> {
        let kind = self.table.socket_state(id)?.kind;
        let taken = self.table.bound(id).is_some();
        match name {
            SocketName::File(name) => {
                let path = Path::here(name);
                self.make_node(path, Special::Socket, NODE_MODE).map_err(|failure| match failure {
                    Failure::Refused(Refusal::Exists) => Refusal::AddressInUse.into(),
                    other @ (Failure::Refused(_) | Failure::Unmeasured(_) | Failure::Unnamed(_) | Failure::Broken(_)) => other,
                })?;
                if taken {
                    self.unlink(path)?;
                    return Err(Refusal::Invalid.into());
                }
                let node = self.existing(path, false)?;
                self.tree.hold(node);
                let mut shown = name.to_vec();
                shown.push(0);
                self.table.name(id, Bound { path: shown, claim: Claim::Node(node) });
            }
            SocketName::Abstract(name) => {
                if taken {
                    return Err(Refusal::Invalid.into());
                }
                let mut shown = vec![0];
                shown.extend_from_slice(name);
                if self.table.named(&shown, kind)?.is_some() {
                    return Err(Refusal::AddressInUse.into());
                }
                self.table.name(id, Bound { path: shown, claim: Claim::Abstract });
            }
            SocketName::Any => {
                if !taken {
                    let shown = self.table.unused_name(kind)?;
                    self.table.name(id, Bound { path: shown, claim: Claim::Abstract });
                }
            }
        }
        Ok(())
    }

    /// `kind` の、`name` の指すソケット。
    fn named_socket(&mut self, name: SocketName<'_>, kind: SocketKind) -> Answer<u64> {
        if self.rules.manner == Manner::Xnu {
            return Err(Failure::Unmeasured(Case::Outside));
        }
        let found = match name {
            SocketName::File(name) => {
                let node = self.existing(Path::here(name), true)?;
                self.tree.permit(node, self.own.identity, crate::tree::WRITE)?;
                self.table.at(node)
            }
            SocketName::Abstract(name) => {
                let mut shown = vec![0];
                shown.extend_from_slice(name);
                self.table.named(&shown, kind)?
            }
            SocketName::Any => None,
        };
        let Some(found) = found else { return Err(Refusal::ConnectionRefused.into()) };
        if self.table.socket_state(found)?.kind != kind {
            return Err(Refusal::WrongType.into());
        }
        Ok(found)
    }

    /// 名前の指す相手につなぐ。
    ///
    /// # 契約
    /// - 拒む: 無いか、たどれなければその理由、書けなければ `Refusal::Denied`、相手の種類が違えば `Refusal::WrongType`、
    ///   待ち受ける相手が居なければ `Refusal::ConnectionRefused`、相手の列が一杯なら `Refusal::WouldBlock`、つながっていれば
    ///   `Refusal::AlreadyConnected`、待ち受けていれば `Refusal::Invalid`、伝文の相手が他を相手にしていれば
    ///   `Refusal::NotPermitted`、区切りのあるソケットの相手は `Failure::Unmeasured`
    /// - 後: つながり、相手の受け付けの列に入る @test(processes_behave_like_linux)
    /// - 変える: self.table, self.tree
    /// - 失敗: 変えうる self.tree — たどったリンクの読んだ時刻だけ @test(a_refused_call_changes_nothing)
    ///
    /// 篩型で絞らない: 名前はどのバイト列でも
    pub fn connect(&mut self, fd: i32, name: SocketName<'_>) -> Answer<()> {
        let id = self.socket_number(fd)?;
        let kind = self.table.socket_state(id)?.kind;
        let peer = self.named_socket(name, kind)?;
        match kind {
            SocketKind::Stream | SocketKind::Packet if !self.table.listening(peer) => Err(Refusal::ConnectionRefused.into()),
            SocketKind::Datagram => Ok(self.table.mail_mut().connect(Peering { from: id, to: peer })?),
            SocketKind::Packet => Err(Failure::Unmeasured(Case::MessagePeer)),
            SocketKind::Stream if self.table.pairs().holds(id) => Err(Refusal::AlreadyConnected.into()),
            SocketKind::Stream if self.table.listening(id) => Err(Refusal::Invalid.into()),
            SocketKind::Stream => {
                if self.table.queue(id, peer)? { Ok(()) } else { Err(Refusal::WouldBlock.into()) }
            }
        }
    }

    /// 伝文のソケットの相手を外す (`AF_UNSPEC` への `connect`)。
    ///
    /// # 契約
    /// - 拒む: ソケットでなければ `Refusal::NotSocket`
    /// - 後: 番地の無い送りは断られる @test(processes_behave_like_linux)
    /// - 変える: self.table
    ///
    /// 篩型で絞らない: 番号はどの値でも
    #[flux_rs::spec(fn(&mut Self, i32) -> Result<(), Failure>)]
    pub fn disconnect(&mut self, fd: i32) -> Answer<()> {
        let id = self.socket_number(fd)?;
        Ok(self.table.mail_mut().disconnect(id)?)
    }

    /// 伝文を一つ送る。`to` が無ければ決めた相手へ。
    ///
    /// # 契約
    /// - 拒む: ソケットでなければ `Refusal::NotSocket`、名前を引けなければ [`Files::connect`] と同じ、他は伝文の送りの理由
    /// - 後: 相手の列に一つ入る @test(processes_behave_like_linux)
    /// - 変える: self.table, self.tree
    /// - 失敗: 変えうる self.table, self.tree — 残っていた失敗と閉じた相手を忘れるか、リンクの読んだ時刻を残す
    ///
    /// 篩型で絞らない: 名前と内容はどれでも
    pub fn send_message(&mut self, fd: i32, to: Option<SocketName<'_>>, data: &[u8]) -> Answer<()> {
        let id = self.socket_number(fd)?;
        let to = match to {
            Some(name) => Some(self.named_socket(name, SocketKind::Datagram)?),
            None => None,
        };
        Ok(self.table.mail_mut().send(Route { from: id, to }, data)?)
    }

    /// 伝文を一つ受ける。
    ///
    /// # 契約
    /// - 拒む: ソケットでなければ `Refusal::NotSocket`、何も無ければ `Refusal::WouldBlock`、相手が替わっていれば一度だけ
    ///   `Refusal::ConnectionReset`
    /// - 後: 入るだけを写し、残りは捨てる @test(processes_behave_like_linux)
    /// - 変える: self.table, out
    /// - 失敗: 変えうる self.table — 残っていた失敗を忘れる
    ///
    /// 篩型で絞らない: 長さはどの値でも
    pub fn receive(&mut self, fd: i32, out: &mut [u8], how: Reception) -> Answer<Datagram> {
        let Reception { keep, dontwait } = how;
        let id = self.socket_number(fd)?;
        let waits = !dontwait && !self.table.description(fd)?.opened.status.has(Status::NONBLOCK);
        let gone = self.table.mail().sender_gone(id);
        let got = self.table.mail_mut().receive(id, out, Taking { keep, waits })?;
        let from = match got.from {
            None => Vec::new(),
            Some(from) => gone.or_else(|| self.table.bound(from).map(|bound| bound.path.clone())).absent(Absent::Unset, Vec::new()),
        };
        Ok(Datagram { copied: got.copied, full: got.full, from })
    }

    /// `AF_INET` の流れのソケットを、空いている記述子に開く。
    ///
    /// # 契約
    /// - 拒む: 記述子が空いていなければ `Refusal::TooManyOpen`
    /// - 後: 番地を持たないソケット @test(processes_behave_like_linux)
    /// - 変える: self.table
    ///
    /// 篩型で絞らない: 引数はどの値でも
    pub fn internet_socket(&mut self, status: Status, close_on_exec: bool) -> Answer<i32> {
        self.table.internet_socket(status, close_on_exec)
    }

    /// 記述子が `AF_INET` のソケットなら、その番地と port (持っていなければ 0.0.0.0:0)。
    #[must_use]
    pub fn internet_endpoint(&self, fd: i32) -> Option<Endpoint> {
        match self.table.description(fd).ok()?.target {
            Target::Inet(id) => Some(self.table.ports().endpoint(id)),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Socket(_) | Target::Outside(_) => None,
        }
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
        let claim = sake_net_core::inet::Claim { transport: Transport::Stream, wanted, reuse: false };
        self.table.ports_mut().bind(id, claim, right).map_err(|taken| {
            Failure::Refused(match taken {
                Taken::InUse => Refusal::AddressInUse,
                Taken::NotHere => Refusal::AddressNotAvailable,
                Taken::Denied => Refusal::Denied,
                Taken::Bound => Refusal::Invalid,
            })
        })
    }

    /// 待ち受けを始める (`listen`)。
    ///
    /// # 契約
    /// - 拒む: ソケットでなければ `Refusal::NotSocket`、伝文のソケットなら `Refusal::NotSupported`、名前が無いか
    ///   つながっていれば `Refusal::Invalid`
    /// - 後: 待てる数は `backlog` (4096 まで) @test(processes_behave_like_linux)
    /// - 変える: self.table
    ///
    /// 篩型で絞らない: 引数はどの値でも
    #[flux_rs::spec(fn(&mut Self, i32, u32) -> Result<(), Failure>)]
    pub fn listen(&mut self, fd: i32, backlog: u32) -> Answer<()> {
        let id = self.socket_number(fd)?;
        if self.table.socket_state(id)?.kind == SocketKind::Datagram {
            return Err(Refusal::NotSupported.into());
        }
        if self.table.bound(id).is_none() || self.table.pairs().holds(id) {
            return Err(Refusal::Invalid.into());
        }
        self.table.listen(id, backlog);
        Ok(())
    }

    /// 待っている接続を受け付ける (`accept`)。
    ///
    /// # 契約
    /// - 拒む: ソケットでなければ `Refusal::NotSocket`、伝文のソケットなら `Refusal::NotSupported`、待ち受けて
    ///   いなければ `Refusal::Invalid`、記述子が空いていなければ `Refusal::TooManyOpen`、接続が無ければ
    ///   `Refusal::WouldBlock`
    /// - 後: つながったソケットの記述子 @test(processes_behave_like_linux)
    /// - 変える: self.table
    ///
    /// 篩型で絞らない: 引数はどの値でも
    #[flux_rs::spec(fn(&mut Self, i32, Status, bool) -> Result<i32, Failure>)]
    pub fn accept(&mut self, fd: i32, status: Status, close_on_exec: bool) -> Answer<i32> {
        let id = self.socket_number(fd)?;
        if self.table.socket_state(id)?.kind == SocketKind::Datagram {
            return Err(Refusal::NotSupported.into());
        }
        if !self.table.listening(id) {
            return Err(Refusal::Invalid.into());
        }
        self.table.accept(id, status, close_on_exec)?.ok_or(Failure::Refused(Refusal::WouldBlock))
    }

    /// ソケットの向きを閉じる (`shutdown`)。
    ///
    /// # 契約
    /// - 拒む: ソケットでなければ `Refusal::NotSocket`、待ち受けていれば `Failure::Unmeasured`
    /// - 後: つながっていれば相手にも伝わる @test(processes_behave_like_linux)
    /// - 変える: self.table
    ///
    /// 篩型で絞らない: 番号はどの値でも
    #[flux_rs::spec(fn(&mut Self, i32, Shut) -> Result<(), Failure>)]
    pub fn shutdown(&mut self, fd: i32, shut: Shut) -> Answer<()> {
        let id = self.socket_number(fd)?;
        if self.table.listening(id) {
            return Err(Failure::Unmeasured(Case::Outside));
        }
        if self.table.mail().holds(id) {
            Ok(self.table.mail_mut().shutdown(id, shut)?)
        } else if self.table.pairs().holds(id) {
            Ok(self.table.pairs_mut().shutdown(id, shut)?)
        } else {
            let socket = self.table.socket_mut(id)?;
            socket.shut = socket.shut.and(shut);
            Ok(())
        }
    }

    /// つながったソケットに届いている内容を写す。読んだことにはしない (`MSG_PEEK`)。
    ///
    /// # 契約
    /// - 拒む: つながったソケットでなければ `Refusal::Invalid`、他は読むのと同じ
    /// - 後: 写した長さ @test(processes_behave_like_linux)
    /// - 変える: out
    ///
    /// 篩型で絞らない: 長さはどの値でも
    #[flux_rs::spec(fn(&Self, i32, &mut [u8]) -> Result<usize, Failure>)]
    pub fn peek(&self, fd: i32, out: &mut [u8]) -> Answer<usize> {
        let id = self.table.paired(fd).ok_or(Failure::Refused(Refusal::Invalid))?;
        Ok(self.table.pairs().peek(id, out)?)
    }

    /// 待ち受けているソケットの記述子か。
    #[must_use]
    pub fn listening(&self, fd: i32) -> bool {
        self.socket_number(fd).is_ok_and(|id| self.table.listening(id))
    }

    /// ソケットの名前 (`sockaddr_un` の種類より後ろ)。無ければ空。
    ///
    /// # 契約
    /// - 拒む: ソケットでなければ `Refusal::NotSocket`
    /// - 後: ファイルの名前は終わりの 0 まで、ファイルの無い名前は始めの 0 から @test(processes_behave_like_linux)
    ///
    /// 篩型で絞らない: 番号はどの値でも
    pub fn socket_name(&self, fd: i32) -> Answer<Vec<u8>> {
        let id = self.socket_number(fd)?;
        Ok(self.table.bound(id).map(|bound| bound.path.clone()).absent(Absent::Unset, Vec::new()))
    }

    /// 相手の名前。
    ///
    /// # 契約
    /// - 拒む: ソケットでなければ `Refusal::NotSocket`、つながったことが無ければ `Refusal::NotConnected`
    /// - 後: 相手が閉じた後は、閉じたときの名前 @test(processes_behave_like_linux)
    ///
    /// 篩型で絞らない: 番号はどの値でも
    pub fn peer_name(&self, fd: i32) -> Answer<Vec<u8>> {
        let id = self.socket_number(fd)?;
        self.table.peer_name(id).ok_or(Failure::Refused(Refusal::NotConnected))
    }
}
