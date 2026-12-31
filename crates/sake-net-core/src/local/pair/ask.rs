//! 組の端を調べる。

use sake_num::{Absent, OrAbsent as _};

use super::{BUDGET, End, Pairs};
use crate::local::{Answer, Ready, Shut, SocketLink, Trouble};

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

    /// 送って相手がまだ読んでいない量の答え (`TIOCOUTQ`)。
    pub fn unsent(&self, id: u64) -> Answer<usize> {
        let end = self.end(id)?;
        if end.hung || self.end(end.peer)?.inbox.is_empty() { Ok(0) } else { Err(Trouble::Unmeasured) }
    }

    /// 待たずにできること。
    ///
    /// # 契約
    /// - 拒む: 書けるかが塊の実の大きさで決まる量なら `Trouble::Unmeasured`
    /// - 後: 相手が閉じれば、読めて書けて切れている @test(sake-net-core local::pair::tests::a_closed_peer_is_reported_once)
    pub fn ready(&self, id: u64) -> Answer<Ready> {
        let end = self.end(id)?;
        if !end.hung && self.end(end.peer)?.charged().saturating_mul(4) > BUDGET {
            return Err(Trouble::Unmeasured);
        }
        let shut = if end.hung { Shut { read: true, write: true } } else { end.shut };
        Ok(Ready { read: !end.inbox.is_empty() || shut.read, write: true, ended: shut.read && shut.write, unread: end.reset, banded: true, shut: shut.read, urgent: false })
    }

    /// `id` の相手の名前。組でなければ `None`。`live` は開いている相手の名前。
    #[must_use]
    pub fn peer_name(&self, id: u64, live: impl Fn(u64) -> Option<Vec<u8>>) -> Option<Vec<u8>> {
        let end = self.0.get(&id)?;
        Some(if end.hung { end.gone.clone() } else { live(end.peer).absent(Absent::NotFound, Vec::new()) })
    }
}
