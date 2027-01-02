//! 受け入れと送受信。

use crate::terminal::Waking;
use sake_net_core::inet::Endpoint;
use sake_net_core::local::Shut;

use crate::{Answer, Case, Failure, Files, Manner, Refusal};
use crate::store::Store;
use crate::table::{READABLE_NOW, Status};

impl<S: Store> Files<S> {
    /// 待っている接続を受け付ける (`accept`)。
    ///
    /// # 契約
    /// - 拒む: 待ち受けていなければ `Refusal::Invalid`、接続が無ければ `Refusal::WouldBlock`
    /// - 後: つながったソケットの記述子 @test(sake-files internet::tests::a_connection_is_accepted_and_carries_bytes)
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
    /// - 失敗: 変えうる self.table — 知らせた切断を忘れる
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
        let sent = self.table.streams_mut().send(id, data);
        if !matches!(sent, Ok(count) if count == data.len()) {
            self.table.starve(id);
        }
        let sent = sent?;
        self.table.stir_far(id, READABLE_NOW);
        if sent > 0 {
            self.table.alert_far(id, Waking::Input);
        }
        // (切れた相手は切断を返すので、相手の残りは消える)
        if let Some(peer) = self.table.streams().refused_by(id) {
            self.table.ports_mut().forget_remnant(peer);
            self.table.alert_socket(id, Waking::Error);
        }
        Ok(sent)
    }

    /// 届いた内容を写す。`keep` なら読んだことにしない。
    ///
    /// # 契約
    /// - 拒む: つながっていなければ `Refusal::NotConnected`、何も無ければ `Refusal::WouldBlock`、切断を知らせる一度は
    ///   `Refusal::ConnectionReset`
    /// - 後: 写した長さ。終わりなら 0 @test(sake-files internet::tests::a_connection_is_accepted_and_carries_bytes)
    pub fn internet_receive(&mut self, fd: i32, out: &mut [u8], keep: bool) -> Answer<usize> {
        let id = self.internet_number(fd)?;
        if !self.table.streams().holds(id) {
            self.internet_unjoined(id)?;
            // (断られた接続は、結果を受け取るまで終わりを読む)
            return if self.table.attempts().of(id).is_some() { Ok(0) } else { Err(Refusal::NotConnected.into()) };
        }
        Ok(if keep { self.table.streams().peek(id, out)? } else { self.table.take_stream(id, out)? })
    }

    /// 向きを閉じる (`shutdown`)。
    ///
    /// # 契約
    /// - 拒む: 待ち受けていれば扱わない使い方、つながっていなければ `Refusal::NotConnected`
    /// - 後: 閉じた向き @test(sake-files internet::tests::a_connection_is_accepted_and_carries_bytes)
    pub fn internet_shutdown(&mut self, fd: i32, shut: Shut) -> Answer<()> {
        let id = self.internet_number(fd)?;
        if self.table.listening(id) {
            return Err(Failure::Unmeasured(Case::InetOperation));
        }
        if !self.table.streams().holds(id) {
            return Err(Refusal::NotConnected.into());
        }
        let finished_before = self.table.streams().halves(id).write;
        self.table.streams_mut().shutdown(id, shut)?;
        if shut.write
            && let Some(peer) = self.table.streams().peer(id)
        {
            self.table.finish_arrived(peer);
            if !finished_before {
                self.table.alert_finished(peer);
            }
        }
        // (受ける向きだけを閉じても、相手には何も届かない)
        if shut.write {
            self.table.stir_far(id, u32::MAX);
        }
        self.table.stir(id, u32::MAX);
        Ok(())
    }
}
