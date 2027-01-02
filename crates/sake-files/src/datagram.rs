//! `AF_INET` の伝文のソケット (UDP) の操作。受け口の規則は `sake_net_core::inet::datagrams` が持つ。

use crate::terminal::Waking;
use sake_net_core::inet::datagrams::{Datagram, LARGEST, Outgoing};
use sake_net_core::inet::{ANY, Endpoint};
use sake_net_core::local::Shut;

use crate::internet::unreached;
use crate::store::Store;
use crate::table::{READABLE_NOW, WRITTEN_OUT};
use crate::{Answer, Files, Reception, Refusal};

/// 届いた伝文の、写した長さと元の長さと送り手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arrival {
    /// 写した長さ。
    pub copied: usize,
    /// 伝文の長さ。
    pub length: usize,
    /// 送り手。向きを閉じた後の終わりには無い。
    pub from: Option<Endpoint>,
}

/// ループバックの番地。
const LOOPBACK: [u8; 4] = [127, 0, 0, 1];

/// ループバックの番地か。
const fn local(address: [u8; 4]) -> bool {
    let [first, ..] = address;
    first == 127
}

/// 送り先の番地。0.0.0.0 は 127.0.0.1、同報は許しが要り、ループバックの外へは呼ぶ側が引き受けたときだけ届く。
fn destination(to: Endpoint, outside: bool) -> Answer<Endpoint> {
    if to.address == ANY {
        return Ok(Endpoint { address: LOOPBACK, ..to });
    }
    if to.address == [255; 4] {
        return Err(Refusal::Denied.into());
    }
    if local(to.address) || outside { Ok(to) } else { Err(Refusal::NetworkUnreachable.into()) }
}

impl<S: Store> Files<S> {
    /// ループバックの番地を持つソケットは、外へは送れない (`EINVAL`)。
    fn source_reaches(&self, id: u64, to: Endpoint) -> Answer<()> {
        let source = self.table.ports().endpoint(id).address;
        if source != ANY && local(source) && !local(to.address) { Err(Refusal::Invalid.into()) } else { Ok(()) }
    }

    /// 相手を決める (`connect`)。`None` は外す (`AF_UNSPEC`)。
    ///
    /// # 契約
    /// - 拒む: 同報は `Refusal::Denied`、引き受けの無いループバックの外は `Refusal::NetworkUnreachable`、
    ///   ループバックの番地から外は `Refusal::Invalid`
    /// - 後: 番地が無ければ空いた port を持つ。外すと、頼まれずに選んだ port は放す
    ///   @test(sake-files datagram::tests::datagrams_reach_the_bound_socket)
    /// - 失敗: 変えうる self.table — port が尽きた時だけ
    pub fn datagram_connect(&mut self, fd: i32, to: Option<Endpoint>) -> Answer<()> {
        let id = self.internet_number(fd)?;
        let Some(to) = to else {
            self.table.datagrams_mut().connect(id, None);
            if self.table.datagrams().chosen(id) {
                self.table.ports_mut().release(id);
            }
            return Ok(());
        };
        let to = destination(to, self.table.networked())?;
        self.source_reaches(id, to)?;
        self.internet_settle(id)?;
        self.table.datagrams_mut().connect(id, Some(to));
        Ok(())
    }

    /// 伝文を一つ送る。`to` が無ければ決めた相手へ。
    ///
    /// # 契約
    /// - 拒む: 長すぎれば `Refusal::MessageTooLong`、知らせていない失敗があれば `Refusal::ConnectionRefused`、
    ///   送り先が無ければ `Refusal::NoDestination`、port 0 へは `Refusal::Invalid`、送る向きを閉じていれば `Refusal::NoReader`、
    ///   届かない番地は [`Files::datagram_connect`] と同じ
    /// - 後: 受けるソケットがあれば積み、無くて決めた相手なら失敗を覚える
    ///   @test(sake-files datagram::tests::datagrams_reach_the_bound_socket)
    /// - 失敗: 変えうる self.table — 知らせた失敗を忘れるか、空いた port を持ったまま断る
    pub fn datagram_send(&mut self, fd: i32, to: Option<Endpoint>, data: &[u8]) -> Answer<()> {
        let id = self.internet_number(fd)?;
        if data.len() > LARGEST {
            return Err(Refusal::MessageTooLong.into());
        }
        if let Some(why) = self.table.datagrams_mut().fault(id) {
            return Err(unreached(why).into());
        }
        let peer = self.table.datagrams().peer(id);
        let to = match to {
            Some(to) if to.port == 0 => return Err(Refusal::Invalid.into()),
            Some(to) => destination(to, self.table.networked())?,
            None => peer.ok_or(crate::Failure::Refused(Refusal::NoDestination))?,
        };
        self.source_reaches(id, to)?;
        self.internet_settle(id)?;
        if self.table.datagrams().shut(id).write {
            return Err(Refusal::NoReader.into());
        }
        // (送り終えた分の空きで、受ける側より先に、送った側が起きる)
        self.table.stir(id, WRITTEN_OUT);
        if !local(to.address) {
            self.table.datagrams_mut().post(Outgoing { id, to, connected: peer == Some(to), data: data.to_vec() });
            return Ok(());
        }
        let mine = self.table.ports().endpoint(id);
        let from = if mine.address == ANY { Endpoint { address: LOOPBACK, ..mine } } else { mine };
        let holders = self.table.ports().datagram_holders(to.port);
        let found = self.table.datagrams().receiver(&holders, to.address, from);
        // (相手を決めた受け口が先。決めていなければ、組で分け合う)
        let found = found.map(|first| match self.table.datagrams().peer(first) {
            Some(_) => first,
            None => self.table.ports().spread(first, from, |member| self.table.datagrams().peer(member).is_none()),
        });
        match found {
            Some(receiver) => {
                self.table.datagrams_mut().deliver(receiver, Datagram { from, data: data.to_vec() });
                self.table.stir(receiver, READABLE_NOW);
                self.table.alert_socket(receiver, Waking::Input);
            }
            None if peer == Some(to) || self.table.reports(id) => {
                self.table.datagrams_mut().refuse(id);
                self.table.stir(id, u32::MAX);
                self.table.alert_socket(id, Waking::Error);
            }
            None => {}
        }
        Ok(())
    }

    /// 伝文を一つ受ける。`out` に入らない分は捨てる。
    ///
    /// # 契約
    /// - 拒む: 知らせていない失敗があれば `Refusal::ConnectionRefused`、何も無ければ `Refusal::WouldBlock`
    /// - 後: 覗くだけでなければ取り除く。受ける向きを閉じていて待つなら、長さ 0
    ///   @test(sake-files datagram::tests::datagrams_reach_the_bound_socket)
    pub fn datagram_receive(&mut self, fd: i32, out: &mut [u8], how: Reception) -> Answer<Arrival> {
        let id = self.internet_number(fd)?;
        if let Some(why) = self.table.datagrams_mut().fault(id) {
            return Err(unreached(why).into());
        }
        let Some(datagram) = self.table.datagrams().front(id) else {
            // (待たない読みは、閉じた後も EAGAIN)
            return if self.table.datagrams().shut(id).read && !how.dontwait { Ok(Arrival { copied: 0, length: 0, from: None }) } else { Err(Refusal::WouldBlock.into()) };
        };
        let mut copied = 0usize;
        for (to, from) in out.iter_mut().zip(&datagram.data) {
            *to = *from;
            copied = copied.saturating_add(1);
        }
        let arrival = Arrival { copied, length: datagram.data.len(), from: Some(datagram.from) };
        if !how.keep {
            self.table.datagrams_mut().consume(id);
        }
        Ok(arrival)
    }

    /// 向きを閉じる (`shutdown`)。
    ///
    /// # 契約
    /// - 拒む: 相手を決めていなければ `Refusal::NotConnected` (向きは閉じる)
    /// - 後: 閉じた向き @test(sake-files datagram::tests::datagrams_reach_the_bound_socket)
    /// - 失敗: 変えうる self.table — 閉じた上で断る
    pub fn datagram_shutdown(&mut self, fd: i32, shut: Shut) -> Answer<()> {
        let id = self.internet_number(fd)?;
        self.table.datagrams_mut().shutdown(id, shut);
        self.table.stir(id, u32::MAX);
        if self.table.datagrams().peer(id).is_some() { Ok(()) } else { Err(Refusal::NotConnected.into()) }
    }
}

#[cfg(test)]
mod tests;
