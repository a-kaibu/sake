//! 待たない接続の成り行き。
//!
//! 待たない `connect` はすぐ戻り、結果は後で知らせる。待ち受けの列が一杯の間は、空くまでつながらない。

use sake_ordered::BTreeMap;

use super::Endpoint;

/// 接続が届かなかったわけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unreached {
    /// 相手が断った。
    Refused,
    /// ネットワークに届かない。
    Network,
    /// 相手の機械に届かない。
    Host,
    /// 返事が無いまま時間が過ぎた。
    TimedOut,
}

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
    /// 機械の外の相手の返事を待っている。
    Dialing {
        /// つなぐ番地。
        to: Endpoint,
        /// ホストに頼んだか。
        asked: bool,
    },
    /// つながった。
    Connected,
    /// 届かなかった。`told` なら、失敗は `SO_ERROR` などで知らせた。
    Failed {
        /// わけ。
        why: Unreached,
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

    /// まだ知らせていない失敗があれば、知らせたことにしてわけを返す。
    ///
    /// # 契約
    /// - 後: 同じ失敗は二度知らせない @test(sake-net-core inet::attempts::tests::a_failure_is_told_once)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも
    pub fn tell(&mut self, id: u64) -> Option<Unreached> {
        match self.0.get_mut(&id) {
            Some(Attempt::Failed { why, told }) if !*told => {
                *told = true;
                Some(*why)
            }
            Some(Attempt::Waiting { .. } | Attempt::Dialing { .. } | Attempt::Connected | Attempt::Failed { .. }) | None => None,
        }
    }

    /// まだホストに頼んでいない接続を、頼んだことにして返す。番号の小さいものから。
    ///
    /// # 契約
    /// - 後: 同じ接続は二度返さない @test(sake-net-core inet::attempts::tests::a_dial_is_asked_once)
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの成り行きでも
    pub fn ask(&mut self) -> Vec<(u64, Endpoint)> {
        let mut dials = Vec::new();
        for (&id, attempt) in &mut self.0 {
            if let Attempt::Dialing { to, asked } = attempt
                && !*asked
            {
                *asked = true;
                dials.push((id, *to));
            }
        }
        dials
    }

    /// ホストの返事を待つ接続があるか。
    #[must_use]
    pub fn dialing(&self) -> bool {
        self.0.values().any(|attempt| matches!(attempt, Attempt::Dialing { .. }))
    }

    /// 待ち受け `server` の列を待っている接続の一つ。番号の小さいものから。
    #[must_use]
    pub fn waiting_for(&self, server: u64) -> Option<(u64, Endpoint)> {
        self.0.iter().find_map(|(id, attempt)| match *attempt {
            Attempt::Waiting { server: wanted, to } if wanted == server => Some((*id, to)),
            Attempt::Waiting { .. } | Attempt::Dialing { .. } | Attempt::Connected | Attempt::Failed { .. } => None,
        })
    }
}

#[cfg(test)]
mod tests;
