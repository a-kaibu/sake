//! 接続の型: 受け取り途中・呼び出し・結果・止め方。

use sake_save::Save;
use crate::inet::Endpoint;
use super::{LARGEST};

/// 受けている途中の recv の入れ物: 長さと、書いた長さと、長さの分を揃えるまで待つか (MSG_WAITALL)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Filling {
    #[save(1)]
    pub(super) len: u32,
    #[save(2)]
    pub(super) got: u32,
    #[save(3)]
    pub(super) all: bool,
}

impl Filling {
    /// 長さ `len` の空の入れ物。
    #[must_use]
    pub const fn new(len: u32, all: bool) -> Filling {
        Filling { len, got: 0, all }
    }

    /// 書いた長さ。
    #[must_use]
    pub const fn got(self) -> u32 {
        self.got
    }

    /// 次に受け取る長さ ([`LARGEST`] まで)。
    #[must_use]
    pub const fn room(self) -> u32 {
        let left = self.len.saturating_sub(self.got);
        if left < LARGEST { left } else { LARGEST }
    }

    /// 入れ物の番地 `base` のうち、次に書く番地。
    #[must_use]
    pub const fn at(self, base: u32) -> u32 {
        base.wrapping_add(self.got)
    }

    /// `count` 書いた後の入れ物。
    #[must_use]
    pub const fn took(self, count: u32) -> Filling {
        Filling { got: self.got.saturating_add(count), ..self }
    }

    /// `count` 受けた後も待つか: 揃えるまで待つ入れ物で、何か届いたがまだ足りない。
    #[must_use]
    pub const fn wants_more(self, count: u32) -> bool {
        self.all && count != 0 && self.got < self.len
    }
}

/// `connect` の行き先と時刻。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dial {
    /// つなぐ番地と port。
    pub to: Endpoint,
    /// 今の時刻 (ナノ秒)。
    pub now: u64,
}

/// `connect` の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Connected {
    /// つながった。
    Joined,
    /// 外へ頼んだ。成り行きは後で分かる ([`Machine::dialing`])。
    Dialing,
    /// この時刻に、この理由で失敗する。
    FailedAt {
        /// 失敗する時刻 (ナノ秒)。
        at: u64,
        /// 理由。
        failure: Failure,
    },
}

/// つながらなかった理由。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Failure {
    /// 相手が待ち受けていない (WSAECONNREFUSED)。
    #[default]
    #[save(1)]
    Refused,
    /// 行き先への道が無い (WSAENETUNREACH)。
    #[save(2)]
    Unreachable,
    /// 行き先にできない番地 (WSAEADDRNOTAVAIL)。
    #[save(3)]
    NoAddress,
    /// 返事が無い (WSAETIMEDOUT)。
    #[save(4)]
    TimedOut,
}

/// 外への網の無い機械が番地 `address` へつないだときの失敗。127.0.0.0/8 は機械の中で、`None`。
///
/// # 契約
/// - 後: 多重の宛先と 255.255.255.255 は `NoAddress`、ほかの機械の外は `Unreachable` @test(sake-net-core winsock::stream::tests::outside_addresses_never_join)
#[must_use]
pub const fn outside(address: [u8; 4]) -> Option<Failure> {
    match address {
        [127, ..] => None,
        [224..=239, ..] | [255, 255, 255, 255] => Some(Failure::NoAddress),
        _ => Some(Failure::Unreachable),
    }
}

/// `shutdown` の閉じる向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// SD_RECEIVE。
    Receive,
    /// SD_SEND。
    Send,
    /// SD_BOTH。
    Both,
}

impl How {
    /// `shutdown` の引数の向き。
    #[must_use]
    pub const fn of(how: u32) -> Option<How> {
        match how {
            0 => Some(How::Receive),
            1 => Some(How::Send),
            2 => Some(How::Both),
            _ => None,
        }
    }
}

/// 受け付けた接続。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Accepted {
    pub(super) end: u64,
    /// 相手の番地。
    pub remote: Endpoint,
}
