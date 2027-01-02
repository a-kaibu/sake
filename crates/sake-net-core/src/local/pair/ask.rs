//! 組の端を調べる。

use sake_num::{Absent, OrAbsent as _};

use super::{BUDGET, End, Pairs};
use crate::local::{Answer, Ready, Shut, SocketLink};

impl Pairs {
    /// `id` の相手の端の番号。
    ///
    /// # 契約
    /// - 後: 端を持てば相手の番号 @test(sake-linux::native processes_behave_like_linux)
    #[must_use]
    pub fn peer(&self, id: u64) -> Option<u64> {
        self.0.get(&id).map(|end| end.peer)
    }

    /// つながりの様子。
    #[must_use]
    pub fn link(&self, id: u64) -> SocketLink {
        match self.0.get(&id) {
            None => SocketLink::Alone,
            Some(end) if end.hung => SocketLink::Cut,
            Some(_) => SocketLink::Joined,
        }
    }

    /// 読んでいない長さ。
    #[must_use]
    pub fn waiting(&self, id: u64) -> Option<usize> {
        self.0.get(&id).map(End::waiting)
    }

    /// 送って相手がまだ読んでいない量の答え (`TIOCOUTQ`)。読み終えていない塊の実の大きさの合計。
    ///
    /// # 契約
    /// - 後: 相手が閉じれば 0 @test(sake-net-core local::pair::tests::a_parted_end_tells_its_peer)
    pub fn unsent(&self, id: u64) -> Answer<usize> {
        let end = self.end(id)?;
        if end.hung { Ok(0) } else { Ok(self.end(end.peer)?.charged()) }
    }

    /// 待たずにできること。
    ///
    /// # 契約
    /// - 後: 相手が閉じれば、読めて書けて切れている @test(sake-net-core local::pair::tests::a_closed_peer_is_reported_once)
    ///   書けるのは、読み終えていない塊の実の大きさの 4 倍が上限以下の間 @test(sake-net-core local::pair::tests::writes_stop_where_linux_stops)
    pub fn ready(&self, id: u64) -> Answer<Ready> {
        let end = self.end(id)?;
        let write = end.hung || self.end(end.peer)?.charged().saturating_mul(4) <= BUDGET;
        let shut = if end.hung { Shut { read: true, write: true } } else { end.shut };
        Ok(Ready { read: !end.inbox.is_empty() || shut.read, write, ended: shut.read && shut.write, unread: end.reset, banded: true, shut: shut.read, urgent: false })
    }

    /// `id` の相手の名前。組でなければ `None`。`live` は開いている相手の名前。
    #[must_use]
    pub fn peer_name(&self, id: u64, live: impl Fn(u64) -> Option<Vec<u8>>) -> Option<Vec<u8>> {
        let end = self.0.get(&id)?;
        Some(if end.hung { end.gone.clone() } else { live(end.peer).absent(Absent::NotFound, Vec::new()) })
    }
}
