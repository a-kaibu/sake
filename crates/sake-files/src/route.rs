//! OS への問い合わせのソケット (Linux の `AF_NETLINK` の経路の口)。
//!
//! 問い合わせを読んで答えを作るのは OS の層で、ここはソケットの番号と届いた答えの列を持つ。

use sake_net_core::inet::datagrams::Datagram;
use sake_net_core::inet::Endpoint;

use crate::processes::Process;
use crate::store::Store;
use crate::table::{Status, Target};
use crate::{Answer, Files, Reception, Refusal};

/// 問い合わせのソケットの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteKind {
    /// `SOCK_RAW`。
    Raw,
    /// `SOCK_DGRAM`。
    Datagram,
}

impl<S: Store> Files<S> {
    /// 問い合わせのソケットを、空いている記述子に開く。
    ///
    /// # 契約
    /// - 拒む: 空いた記述子が無ければ `Refusal::TooManyOpen`
    /// - 後: 番号を持たないソケット @test(sake-files route::tests::answers_are_read_in_order)
    /// - 変える: self.table
    ///
    /// 篩型で絞らない: どの値でも
    pub fn route_socket(&mut self, kind: RouteKind, status: Status, close_on_exec: bool) -> Answer<i32> {
        self.table.route_socket(kind, status, close_on_exec)
    }

    /// ソケットの番号を決める (`bind`)。`wanted` が 0 なら、空いていれば `process`、埋まっていれば負の番号を選ぶ。
    ///
    /// # 契約
    /// - 拒む: 番号が他のソケットのものなら `Refusal::AddressInUse`、決まった番号と違えば `Refusal::Invalid`
    /// - 後: 同じ番号のソケットは二つ無い @test(sake-files route::tests::numbers_are_not_shared)
    /// - 変える: self.table
    ///
    /// 篩型で絞らない: どの値でも (ゲストが決める)
    pub fn route_bind(&mut self, fd: i32, wanted: u32, process: Process) -> Answer<()> {
        let id = self.route_number(fd)?;
        self.table.route_bind(id, wanted, process.0)
    }

    /// ソケットの番号 (決まっていなければ 0)。
    ///
    /// # 契約
    /// - 拒む: 問い合わせのソケットでなければ `Refusal::NotSocket`
    /// - 後: 決めた番号 @test(sake-files route::tests::numbers_are_not_shared)
    ///
    /// 篩型で絞らない: どの値でも
    pub fn route_name(&self, fd: i32) -> Answer<u32> {
        let id = self.route_number(fd)?;
        Ok(self.table.route_port(id))
    }

    /// 記述子が問い合わせのソケットか。
    #[must_use]
    pub fn routing(&self, fd: i32) -> bool {
        self.route_number(fd).is_ok()
    }

    /// 答えの伝文を積む。
    ///
    /// # 契約
    /// - 拒む: 問い合わせのソケットでなければ `Refusal::NotSocket`
    /// - 後: 積んだ順に読める @test(sake-files route::tests::answers_are_read_in_order)
    /// - 変える: self.table
    ///
    /// 篩型で絞らない: どの値でも
    pub fn route_answer(&mut self, fd: i32, data: Vec<u8>) -> Answer<()> {
        let id = self.route_number(fd)?;
        self.table.datagram_arrived(id, Datagram { from: Endpoint::default(), data });
        Ok(())
    }

    /// 答えを一つ読む。`out` に入らない分は捨てる。読んだ長さと伝文の長さを答える。
    ///
    /// # 契約
    /// - 拒む: 答えが無ければ `Refusal::WouldBlock`
    /// - 後: 覗くだけでなければ取り除く @test(sake-files route::tests::answers_are_read_in_order)
    /// - 変える: self.table, out
    ///
    /// 篩型で絞らない: どの値でも
    pub fn route_receive(&mut self, fd: i32, out: &mut [u8], how: Reception) -> Answer<(usize, usize)> {
        let id = self.route_number(fd)?;
        let Some(datagram) = self.table.datagrams().front(id) else { return Err(Refusal::WouldBlock.into()) };
        let mut copied = 0usize;
        for (to, from) in out.iter_mut().zip(&datagram.data) {
            *to = *from;
            copied = copied.saturating_add(1);
        }
        let length = datagram.data.len();
        if !how.keep {
            self.table.datagrams_mut().consume(id);
        }
        Ok((copied, length))
    }

    fn route_number(&self, fd: i32) -> Answer<u64> {
        match self.table.description(fd)?.target {
            Target::Route(id) => Ok(id),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Socket(_) | Target::Inet(_) | Target::Outside(_) => Err(Refusal::NotSocket.into()),
        }
    }
}

#[cfg(test)]
mod tests;
