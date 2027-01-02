//! ソケットの呼び出し。判断は `sake_linux_core::socket`、状態は `sake_files` が持つ。

mod setup;
mod transfer;
mod all;
mod message;
mod listing;
mod framed;
pub(super) use listing::Listed;
pub(super) use framed::{Framed, Shot};
mod passing;
mod flow;
mod tcp;
mod serve;

use crate::end::state;
use sake_files::{Carried, Family, SocketKind};
use sake_linux_core::errno::Errno;
use sake_linux_core::socket::{self, Kind, Message};

use super::*;

/// 一度に送り受けする長さの上限 (これより長い送りは、持てる量を超える)。
const MOST_SENT: u64 = 1 << 20;

/// 受けた伝文の答え。
pub(super) struct Got {
    /// 呼び出しの答えにする長さ。
    pub(super) length: u64,
    /// 送り手の名前。無ければ空。
    pub(super) from: Vec<u8>,
    /// 入らない分を捨てた。
    pub(super) truncated: bool,
}

/// `msghdr` の欄。
struct Header {
    name: Address,
    name_length: u32,
    pieces: Vec<Piece>,
    control: Address,
    control_length: u64,
}

/// 一度受けたもの。
struct Arrived {
    /// 受けた長さ。
    got: u64,
    /// 送り手の番地。
    from: Vec<u8>,
    /// 伝文を切り詰めたか。
    truncated: bool,
    /// 届いた記述子などの補助の内容。
    carried: Carried,
    /// `msg_flags` にそのまま返す旗。
    returned: u32,
}

/// 並びの長さの合計。
fn total(pieces: &[Piece]) -> u64 {
    pieces.iter().fold(0, |sum, (_, length)| sum.saturating_add(*length))
}

/// 伝文のソケットの送り受けの旗。帯の外 (`MSG_OOB`) は EOPNOTSUPP、他の知らない旗は扱わない使い方。
fn datagram_message(flags: u32) -> Result<Message, Failure> {
    if flags & OUT_OF_BAND != 0 {
        return Err(Errno::NotSupported.into());
    }
    socket::message(flags).ok_or(Failure::Unsupported(Case::SocketOperation))
}

/// `AF_UNIX` の名前の `sockaddr_un`。
fn local_address(name: &[u8]) -> Result<Vec<u8>, Failure> {
    let family = u16::try_from(socket::LOCAL).map_err(|_| state("家族の番号"))?;
    Ok([family.to_le_bytes().as_slice(), name].concat())
}

/// TCP の送り受けの旗。
const fn internet_message(flags: u32) -> Result<Message, Failure> {
    match socket::message(flags) {
        Some(message) if !message.whole => Ok(message),
        Some(_) | None => Err(Failure::Unsupported(Case::SocketOperation)),
    }
}

/// 送り受けする内容を置く所。
fn room(length: u64) -> Result<Vec<u8>, Failure> {
    let size = usize::try_from(length.min(MOST_SENT)).map_err(|_| state("送り受けする長さ"))?;
    Ok(vec![0; size])
}
/// `msghdr` の欄の数。
const HEADER_FIELDS: usize = 7;
/// `msg_controllen` の欄の番号。
const CONTROL_LENGTH_FIELD: u64 = 5;
/// `msg_flags` の欄の番号。
const FLAGS_FIELD: u64 = 6;
/// 出力の旗の MSG_TRUNC。
const TRUNCATED: u32 = 0x20;
/// MSG_CTRUNC。
const CONTROL_TRUNCATED: u32 = 0x8;
/// 一度の呼び出しの並びの数の上限 (`UIO_MAXIOV`)。
const MOST_PIECES: u64 = 1024;
/// MSG_OOB。
const OUT_OF_BAND: u32 = 1;
/// `msg_namelen` を切る長さ ([`STORAGE`])。
const STORAGE_LENGTH: u32 = 128;
/// `connect` の番地の長さの上限 (`sockaddr_storage`。超えると EINVAL)。
const STORAGE: usize = 128;
/// `socketcall` の番号の上限 (`SYS_SENDMMSG`)。
const LAST_OPERATION: u32 = 20;
/// `socketcall` の `sendmmsg`。
const SEND_MESSAGES: u32 = 20;
/// MSG_DONTWAIT。
const DONT_WAIT: u32 = 0x40;
/// `socketcall` の `socket`。
const MAKE: u32 = 1;
/// `socketcall` の `bind`。
const BIND: u32 = 2;
/// `socketcall` の `listen`。
const LISTEN: u32 = 4;
/// `socketcall` の `accept`。
const ACCEPT: u32 = 5;
/// `socketcall` の `send`。
const SEND: u32 = 9;
/// `socketcall` の `recv`。
const RECEIVE: u32 = 10;
/// `socketcall` の `sendto`。
const SEND_TO: u32 = 11;
/// `socketcall` の `recvfrom`。
const RECEIVE_FROM: u32 = 12;
/// `socketcall` の `shutdown`。
const SHUTDOWN: u32 = 13;
/// `socketcall` の `setsockopt`。
const WRITE_SETTING: u32 = 14;
/// `socketcall` の `getsockopt`。
const READ_SETTING: u32 = 15;
/// `socketcall` の `sendmsg`。
const SEND_MESSAGE: u32 = 16;
/// `socketcall` の `recvmsg`。
const RECEIVE_MESSAGE: u32 = 17;
/// `socketcall` の `accept4`。
const ACCEPT_WITH: u32 = 18;
/// `socketcall` の `getsockname`。
const NAME: u32 = 6;
/// `socketcall` の `getpeername`。
const PEER_NAME: u32 = 7;
/// `socketcall` の `connect`。
const CONNECT: u32 = 3;
/// `socketcall` の `socketpair`。
const PAIR: u32 = 8;

/// どちらの名前を聞くか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    /// 自分 (getsockname)。
    Own,
    /// 相手 (getpeername)。
    Peer,
}

/// `SOL_SOCKET`。
const SOCKET_LEVEL: u32 = 1;

/// `AF_UNIX` のソケットは `SOL_SOCKET` の設定だけを持ち、他の階層は EOPNOTSUPP (Linux)。
fn unix_level(family: Family, level: u32) -> Result<(), Failure> {
    if family == Family::Local && level != SOCKET_LEVEL { Err(Errno::NotSupported.into()) } else { Ok(()) }
}

/// ファイルの層の持つソケットの種類の、呼び出しの判断の側の値。
pub(crate) const fn socket_kind(kind: SocketKind) -> Kind {
    match kind {
        SocketKind::Stream => Kind::Stream,
        SocketKind::Datagram => Kind::Datagram,
        SocketKind::Packet => Kind::Packet,
    }
}

