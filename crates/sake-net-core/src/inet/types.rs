//! 番地・種類・開け方と、表の行の型。

use sake_save::Save;
use super::{ANY, FIRST_CHOSEN, LAST_CHOSEN, WINDOWS_FIRST_CHOSEN, WINDOWS_LAST_CHOSEN, local};

/// 番地と port。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Endpoint {
    /// IPv4 の番地。
    pub address: [u8; 4],
    /// port。0 は決まっていない。
    pub port: u16,
}

/// port の決まりを持つ OS。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stack {
    /// 0.0.0.0 は同じ port のどの番地とも重なる。選ぶ port は 32768 から。
    Linux,
    /// 0.0.0.0 と決まった番地は、同じ port を別々に持てる。選ぶ port は 49152 から (guest/winbind.golden)。
    Windows,
}

impl Stack {
    /// 二つの番地と port を、同時には持てないか。
    pub(super) fn clashes(self, first: Endpoint, second: Endpoint) -> bool {
        let wild = match self {
            Stack::Linux => first.address == ANY || second.address == ANY,
            Stack::Windows => false,
        };
        first.port == second.port && (first.address == second.address || wild)
    }

    /// この機械の番地として持てるか。Windows は、群れと同報の番地を持たせない (guest/winbind.golden)。
    pub(super) const fn holds(self, address: [u8; 4]) -> bool {
        let [first, ..] = address;
        local(address) && (matches!(self, Stack::Linux) || first < 224)
    }

    /// 選ぶ port の始めと終わり。
    pub(super) const fn chosen(self) -> (u16, u16) {
        match self {
            Stack::Linux => (FIRST_CHOSEN, LAST_CHOSEN),
            Stack::Windows => (WINDOWS_FIRST_CHOSEN, WINDOWS_LAST_CHOSEN),
        }
    }
}

/// 運び方。port の表は運び方ごとに別。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Transport {
    /// TCP。
    Stream,
    /// UDP。
    Datagram,
}

/// 頼む人の持つ権利。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Right {
    /// 1024 未満の port も持てる。
    Privileged,
    /// 持てない。
    Ordinary,
}

/// port を分け合う組の頼み (`SO_REUSEPORT`)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Group {
    /// 組に入らない。
    #[default]
    Alone,
    /// 同じ利用者の組に入る。
    Joined {
        /// ソケットを作った利用者。
        owner: u32,
    },
}

impl Group {
    /// 二つの頼みが同じ組か。
    ///
    /// # 契約
    /// - 後: 双方が同じ利用者の組に入る時だけ `true` @test(sake-net-core inet::group::tests::only_one_owner_shares)
    #[must_use]
    pub const fn shares(self, other: Group) -> bool {
        match (self, other) {
            (Group::Joined { owner: mine }, Group::Joined { owner: theirs }) => mine == theirs,
            (Group::Alone, _) | (_, Group::Alone) => false,
        }
    }
}

/// port を頼む中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Claim {
    /// 運び方。
    pub transport: Transport,
    /// 頼む番地と port。port が 0 なら選ぶ。
    pub wanted: Endpoint,
    /// 使い回しを頼んだ。
    pub reuse: bool,
    /// port を分け合う組。
    pub group: Group,
}

/// port を持てない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    /// 重なる番地と port を他が持つ (`EADDRINUSE`)。
    InUse,
    /// この機械の番地でない (`EADDRNOTAVAIL`)。
    NotHere,
    /// 特権の要る port (`EACCES`)。
    Denied,
    /// もう持っている (`EINVAL`)。
    Bound,
}

/// 閉じた後に残る接続の様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lingering {
    /// 自分の番地。
    pub local: Endpoint,
    /// 相手の番地。
    pub remote: Endpoint,
    /// 相手の終わりも届いた。
    pub both: bool,
    /// 消えるまでの秒。
    pub seconds: u64,
}

/// `/proc/net` の表に並ぶ状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InternetState {
    /// つながっている。
    Established,
    /// 接続の返事を待っている。
    SynSent,
    /// 相手の終わりを待っている。
    FinWait2,
    /// 双方が終えた後に残っている。
    TimeWait,
    /// 相手を決めていない伝文。
    Closed,
    /// 相手が終えた。
    CloseWait,
    /// 待ち受けている。
    Listening,
}

/// `/proc/net/tcp` と `udp` の一行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InternetRow {
    /// 自分の番地。
    pub local: Endpoint,
    /// 相手の番地。
    pub remote: Endpoint,
    /// 状態。
    pub state: InternetState,
    /// 読んでいない量。待ち受けなら待っている接続の数。
    pub received: usize,
    /// 作った利用者。
    pub user: u32,
    /// inode 番号。
    pub inode: u64,
    /// 入らずに捨てた伝文の数。
    pub dropped: u32,
    /// 閉じた後に残る秒。
    pub remaining: u64,
}
