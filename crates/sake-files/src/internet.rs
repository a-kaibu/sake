//! `AF_INET` の流れのソケットの操作。番地と port の表と流れの状態は `sake_net_core::inet` が持つ。

use sake_net_core::inet::{ANY, Claim, Endpoint, Right, Taken, Transport};
use sake_net_core::local::Shut;

use crate::store::Store;
use crate::table::{Status, Target};
use crate::{Answer, Case, Failure, Files, Refusal};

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
        self.table.internet_socket(status, close_on_exec)
    }

    /// 記述子が `AF_INET` のソケットなら、その番地と port (持っていなければ 0.0.0.0:0)。
    #[must_use]
    pub fn internet_endpoint(&self, fd: i32) -> Option<Endpoint> {
        match self.table.description(fd).ok()?.target {
            Target::Inet(id) => Some(self.table.internet_local(id)),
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
        let claim = Claim { transport: Transport::Stream, wanted, reuse: false };
        self.table.ports_mut().bind(id, claim, right).map_err(taken)
    }

    pub(crate) fn internet_number(&self, fd: i32) -> Answer<u64> {
        match self.table.description(fd)?.target {
            Target::Inet(id) => Ok(id),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Socket(_) | Target::Outside(_) => Err(Refusal::NotSocket.into()),
        }
    }

    /// 番地を持たないソケットに、空いた port を持たせる。
    fn internet_settle(&mut self, id: u64) -> Answer<()> {
        if self.table.ports().endpoint(id).port != 0 {
            return Ok(());
        }
        let claim = Claim { transport: Transport::Stream, wanted: Endpoint { address: ANY, port: 0 }, reuse: false };
        self.table.ports_mut().bind(id, claim, Right::Ordinary).map_err(taken)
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
        let id = self.internet_number(fd)?;
        if self.table.streams().holds(id) {
            return Err(Refusal::Invalid.into());
        }
        self.internet_settle(id)?;
        self.table.ports_mut().listening(id);
        self.table.listen(id, backlog);
        Ok(())
    }

    /// ループバックの `to` で待ち受けるソケットにつなぐ (`connect`)。0.0.0.0 は 127.0.0.1。
    ///
    /// # 契約
    /// - 拒む: つながっているか待ち受けていれば `Refusal::AlreadyConnected`、ループバックの外は
    ///   `Refusal::NetworkUnreachable`、待ち受けが無ければ `Refusal::ConnectionRefused`、列が一杯なら `Refusal::WouldBlock`
    /// - 後: 受け付けを待つ接続ができる @test(sake-files internet::tests::a_connection_is_accepted_and_carries_bytes)
    /// - 変える: self.table
    /// - 失敗: 変えうる self.table — 空いた port を持ったまま断る
    ///
    /// 篩型で絞らない: 番地はどの値でも (ゲストが決める)
    pub fn internet_connect(&mut self, fd: i32, to: Endpoint) -> Answer<()> {
        let id = self.internet_number(fd)?;
        if self.table.streams().holds(id) || self.table.listening(id) {
            return Err(Refusal::AlreadyConnected.into());
        }
        let to = if to.address == ANY { Endpoint { address: [127, 0, 0, 1], ..to } } else { to };
        let [first, ..] = to.address;
        if first != 127 {
            return Err(Refusal::NetworkUnreachable.into());
        }
        self.internet_settle(id)?;
        let server = self.table.ports().listener(Transport::Stream, to).ok_or(Failure::Refused(Refusal::ConnectionRefused))?;
        if self.table.internet_queue(id, server, to)? { Ok(()) } else { Err(Refusal::WouldBlock.into()) }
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
        let id = self.internet_number(fd)?;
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
            return Err(Refusal::NoReader.into());
        }
        Ok(self.table.streams_mut().send(id, data)?)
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
            return Err(Refusal::NotConnected.into());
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
        Ok(self.table.streams_mut().shutdown(id, shut)?)
    }
}

#[cfg(test)]
mod tests;
