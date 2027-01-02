//! 同じ機械の中のソケット (Unix の `AF_UNIX`) の状態と規則。
//!
//! OS の番号も旗も持たない。断る理由は [`Trouble`] で返し、呼ぶ側が自分の OS の誤りに読み替える。

mod listeners;
mod mail;
mod pair;

use sake_save::Save;

pub use listeners::{Arrival, Listeners};
pub use mail::{LARGEST, Mail, Peering, Received, Route, Taking};
pub use pair::{CHUNK, Ends, Pairs, Sent, Taken};

/// 閉じる向き。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Shut {
    /// 受ける向き。
    pub read: bool,
    /// 送る向き。
    pub write: bool,
}

impl Shut {
    /// 両方の向きを合わせる。
    #[must_use]
    pub const fn and(self, other: Shut) -> Shut {
        Shut { read: self.read || other.read, write: self.write || other.write }
    }

    /// 相手の側では、受ける向きと送る向きが入れ替わる。
    const fn mirrored(self) -> Shut {
        Shut { read: self.write, write: self.read }
    }
}

/// 待たずにできること。ソケットでないものの答えも同じ形で表す。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ready {
    /// 読める。
    pub read: bool,
    /// 書ける。
    pub write: bool,
    /// 書く側が全て閉じたパイプを読む側か、繋がっていない流れのソケット。
    pub ended: bool,
    /// 読む側が全て閉じたパイプへ書く側。
    pub unread: bool,
    /// 優先の帯にも書けるソケット。
    pub banded: bool,
    /// 相手が閉じたソケット (`POLLRDHUP`)。
    pub shut: bool,
    /// 優先の知らせがある (パケットモードの端末の `POLLPRI`)。
    pub urgent: bool,
}

/// ソケットのつながり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SocketLink {
    /// つながったことが無い。
    Alone,
    /// 相手がいる。
    Joined,
    /// 相手が閉じた。
    Cut,
    /// 伝文のソケット。
    Message {
        /// 相手にしているソケットの数。
        referrers: usize,
        /// 接続済みか。
        established: bool,
    },
}

/// 答えを返せない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// 送る向きが閉じているか、相手が受けないか閉じている。
    NoReader,
    /// 今は読むものが無いか、相手の列が一杯。
    WouldBlock,
    /// 相手が、届いた内容を読み残して閉じたか、相手を替えて捨てた。
    ConnectionReset,
    /// 決めた相手が閉じている。
    ConnectionRefused,
    /// 相手が決まっていない。
    NotConnected,
    /// 相手が他を相手にしている。
    NotPermitted,
    /// 伝文が長すぎる。
    MessageTooLong,
    /// 持てる量に届きうる。塊の実の大きさを確かめていないので答えない。
    Unmeasured,
    /// 内部の表が食い違っている。
    Broken(&'static str),
}

/// 答えか、返せない理由。
pub type Answer<T> = Result<T, Trouble>;
