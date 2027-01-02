//! `WSASend`・`WSARecv` の旗の分け方 (guest/wsasend.golden)。

use crate::inet::Transport;

/// 受ける側。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Receiver {
    /// UDP。
    Datagram,
    /// 待つ TCP。
    Waiting,
    /// 待たない TCP。
    Polling,
}

/// MSG_OOB。
const OOB: u32 = 1;
/// MSG_PEEK。
const PEEK: u32 = 2;
/// MSG_DONTROUTE。
const DONTROUTE: u32 = 4;
/// MSG_WAITALL。
const WAITALL: u32 = 8;
/// MSG_PUSH_IMMEDIATE。
const PUSH_IMMEDIATE: u32 = 0x20;
/// MSG_PARTIAL。
const PARTIAL: u32 = 0x8000;
/// 測った、受け付けない旗。
const REFUSED: u32 = 0x1_0000;

/// 送りの旗の行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outgoing {
    /// 送る。
    Send,
    /// WSAEOPNOTSUPP。
    NotSupported,
    /// 測っていない (TCP の緊急のデータを含む)。
    Unmeasured,
}

/// 受け方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taking {
    /// ある分を取り出す。
    Some,
    /// 残したまま読む。
    Peek,
    /// 入れ物が埋まるまで待つ。
    All,
}

/// 受けの旗の行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Incoming {
    /// 受ける。
    Take(Taking),
    /// WSAEOPNOTSUPP。`clears` なら旗の置き場を 0 にする。
    NotSupported {
        /// 旗の置き場を 0 にする。
        clears: bool,
    },
    /// 測っていない。
    Unmeasured,
}

/// 送りの旗 `flags`。
///
/// # 契約
/// - 後: 送るのは旗なし・経路を通さない・分けた送りだけ @test(sake-net-core socket::flag_tests::transfer_flags_are_sorted)
///   @test(sake::guests wsasend::the_default_host_matches_windows)
#[must_use]
pub const fn outgoing(flags: u32, transport: Transport) -> Outgoing {
    match flags {
        0 | DONTROUTE | PARTIAL => Outgoing::Send,
        PEEK | WAITALL | PUSH_IMMEDIATE | REFUSED => Outgoing::NotSupported,
        OOB if matches!(transport, Transport::Datagram) => Outgoing::NotSupported,
        _ => Outgoing::Unmeasured,
    }
}

/// 受けの旗 `flags`。
///
/// # 契約
/// - 後: 残して読むのは MSG_PEEK だけ、埋まるまで待つのは待つ TCP の MSG_WAITALL だけ
///   @test(sake-net-core socket::flag_tests::transfer_flags_are_sorted)
#[must_use]
pub const fn incoming(flags: u32, receiver: Receiver) -> Incoming {
    match flags {
        0 | PUSH_IMMEDIATE | PARTIAL => Incoming::Take(Taking::Some),
        PEEK => Incoming::Take(Taking::Peek),
        WAITALL if matches!(receiver, Receiver::Waiting) => Incoming::Take(Taking::All),
        WAITALL => Incoming::NotSupported { clears: true },
        OOB if matches!(receiver, Receiver::Datagram) => Incoming::NotSupported { clears: true },
        DONTROUTE | REFUSED => Incoming::NotSupported { clears: false },
        _ => Incoming::Unmeasured,
    }
}
