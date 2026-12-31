//! 伝文のソケットの今の様子を調べる。

use sake_num::{Absent, OrAbsent as _};

use super::{Mail, QUEUE};
use crate::local::pair::BUDGET;
use crate::local::{Answer, Ready, Shut, Trouble};

impl Mail {
    /// 決めた相手。
    #[must_use]
    pub fn peer(&self, id: u64) -> Option<u64> {
        self.0.get(&id).and_then(|one| one.peer)
    }

    /// 閉じた相手の名前。
    #[must_use]
    pub fn gone(&self, id: u64) -> Option<Vec<u8>> {
        self.0.get(&id).map(|one| one.gone.clone())
    }

    /// 先頭の伝文の送り手が閉じたときの名前。
    #[must_use]
    pub fn sender_gone(&self, id: u64) -> Option<Vec<u8>> {
        self.0.get(&id).and_then(|one| one.letters.front()).and_then(|letter| letter.gone.clone())
    }

    /// 先頭の伝文の長さ (`FIONREAD`)。
    #[must_use]
    pub fn waiting(&self, id: u64) -> Option<usize> {
        self.0.get(&id).map(|one| one.letters.front().map(|letter| letter.data.len()).absent(Absent::Empty, 0))
    }

    /// 送って読まれていない量の答え (`TIOCOUTQ`)。
    pub fn unsent(&self, id: u64) -> Answer<usize> {
        if self.charged(id) == 0 { Ok(0) } else { Err(Trouble::Unmeasured) }
    }

    /// `/proc/net/unix` の、相手にしているソケットの数と、接続済みか。
    #[must_use]
    pub fn referred(&self, id: u64) -> Option<(usize, bool)> {
        let one = self.0.get(&id)?;
        Some((self.0.values().filter(|other| other.peer == Some(id)).count(), one.established))
    }

    /// 待たずにできること。
    ///
    /// # 契約
    /// - 拒む: 書けるかが伝文の実の大きさで決まる量なら `Trouble::Unmeasured`
    /// - 後: 相手の列が一杯なら書けない @test(sake-net-core local::mail::tests::letters_arrive_one_by_one)
    pub fn ready(&self, id: u64) -> Answer<Ready> {
        let one = self.at(id)?;
        if self.charged(id).saturating_mul(4) > BUDGET {
            return Err(Trouble::Unmeasured);
        }
        let full = one.peer.and_then(|peer| self.0.get(&peer)).is_some_and(|other| other.peer != Some(id) && other.letters.len() > QUEUE);
        let Shut { read, write } = one.shut;
        Ok(Ready { read: !one.letters.is_empty() || read, write: !full, ended: read && write, unread: one.reset, banded: !full, shut: read, urgent: false })
    }
}
