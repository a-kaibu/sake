//! 待たない接続の成り行き。
//!
//! 待たない `connect` はすぐ戻り、結果は後で知らせる。待ち受けの列が一杯の間は、空くまでつながらない。

use sake_ordered::BTreeMap;

use super::Endpoint;

/// まだ知らせていない接続の成り行き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attempt {
    /// 待ち受け `server` の列が空くのを待っている。
    Waiting {
        /// つなぐ相手の待ち受け。
        server: u64,
        /// つないだ番地。
        to: Endpoint,
    },
    /// つながった。
    Connected,
    /// 断られた。`told` なら、失敗は `SO_ERROR` などで知らせた。
    Refused {
        /// 失敗を知らせたか。
        told: bool,
    },
}

/// 接続の成り行きの全て。鍵はつなぐ側のソケットの番号。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Attempts(BTreeMap<u64, Attempt>);

impl Attempts {
    /// 成り行きが一つも無い状態。
    #[must_use]
    pub const fn new() -> Attempts {
        Attempts(BTreeMap::new())
    }

    /// ソケット `id` の成り行きを決める。
    pub fn set(&mut self, id: u64, attempt: Attempt) {
        self.0.insert(id, attempt);
    }

    /// ソケット `id` の成り行き。
    #[must_use]
    pub fn of(&self, id: u64) -> Option<Attempt> {
        self.0.get(&id).copied()
    }

    /// ソケット `id` の成り行きを忘れる。
    pub fn forget(&mut self, id: u64) {
        self.0.remove(&id);
    }

    /// まだ知らせていない失敗があれば、知らせたことにして `true`。
    ///
    /// # 契約
    /// - 後: 同じ失敗は二度知らせない @test(sake-net-core inet::attempts::tests::a_failure_is_told_once)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも
    pub fn tell(&mut self, id: u64) -> bool {
        match self.0.get_mut(&id) {
            Some(attempt) if *attempt == (Attempt::Refused { told: false }) => {
                *attempt = Attempt::Refused { told: true };
                true
            }
            Some(_) | None => false,
        }
    }

    /// 待ち受け `server` の列を待っている接続の一つ。番号の小さいものから。
    #[must_use]
    pub fn waiting_for(&self, server: u64) -> Option<(u64, Endpoint)> {
        self.0.iter().find_map(|(id, attempt)| match *attempt {
            Attempt::Waiting { server: wanted, to } if wanted == server => Some((*id, to)),
            Attempt::Waiting { .. } | Attempt::Connected | Attempt::Refused { .. } => None,
        })
    }
}

#[cfg(test)]
mod tests;
