//! ソケットの要求 (受け付け・接続・送受信・shutdown) の欄の確かめ。欄の扱いは Linux 6.8 の `io_uring/net.c` による。

use super::slots::Destination;
use super::entry::{Entry, SELECT};
use super::framed::Framing;
use super::operation::{Operation, Unprepared};

/// `IORING_OP_SENDMSG`。
pub(super) const SEND_MESSAGE: u8 = 9;
/// `IORING_OP_RECVMSG`。
pub(super) const RECEIVE_MESSAGE: u8 = 10;
/// `IORING_OP_ACCEPT`。
pub(super) const ACCEPT: u8 = 13;
/// `IORING_OP_CONNECT`。
pub(super) const CONNECT: u8 = 16;
/// `IORING_OP_SEND`。
pub(super) const SEND: u8 = 26;
/// `IORING_OP_RECV`。
pub(super) const RECEIVE: u8 = 27;
/// `IORING_OP_SHUTDOWN`。
pub(super) const SHUTDOWN: u8 = 34;
/// `IORING_OP_SOCKET`。
pub(super) const SOCKET: u8 = 45;
/// `SOCK_TYPE_MASK`。
const TYPE_MASK: u32 = 0xf;
/// `IORING_RECVSEND_POLL_FIRST`。
const POLL_FIRST: u16 = 1;
/// `IORING_RECV_MULTISHOT`。
const MULTISHOT: u16 = 1 << 1;
/// `IORING_RECVSEND_FIXED_BUF`。
const FIXED_BUFFER: u16 = 1 << 2;
/// `IORING_ACCEPT_MULTISHOT`。
const ACCEPT_MULTISHOT: u16 = 1;
/// `SOCK_NONBLOCK` と `SOCK_CLOEXEC`。
const NONBLOCK: u32 = 0o4000;
const CLOSE_ON_EXEC: u32 = 0o2_000_000;
/// `MSG_DONTWAIT`。
const DONT_WAIT: u32 = 0x40;
/// `MSG_WAITALL`。
const WAIT_ALL: u32 = 0x100;
/// `MSG_NOSIGNAL`。
const NO_SIGNAL: u32 = 0x4000;

/// 送るか受けるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sending {
    /// send と sendto。`to` は番地とその長さ。
    Send {
        /// 番地。
        to: u64,
        /// 番地の長さ。
        to_length: u16,
    },
    /// recv。
    Receive,
    /// sendmsg。
    SendMessage,
    /// recvmsg。
    ReceiveMessage,
    /// 繰り返す recvmsg。受け付けで `msghdr` の場所の長さを読んだもの。
    ReceiveFramed(Framing),
}

impl Sending {
    /// 受ける向きか。
    #[must_use]
    pub const fn receives(self) -> bool {
        matches!(self, Sending::Receive | Sending::ReceiveMessage | Sending::ReceiveFramed(_))
    }
}

/// 受けるバッファの指し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// 要求の番地。
    Address,
    /// 組から選ぶ。
    Group(u16),
    /// 組 `group` から選んで使いかけのバッファ (`MSG_WAITALL` の続き)。番地と長さは要求の欄に置く。
    Held {
        /// 組。
        group: u16,
        /// バッファの番号。
        id: u16,
        /// バッファの番地。
        buffer: u64,
    },
}

/// 送受信の待ち方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Manner {
    /// 始めから使えるのを待つ (`IORING_RECVSEND_POLL_FIRST`)。
    pub poll_first: bool,
    /// 待てないなら EAGAIN (`MSG_DONTWAIT`)。
    pub dont_wait: bool,
    /// 全て移すまで待つ (`MSG_WAITALL`)。
    pub wait_all: bool,
    /// 受け取るたびに答えを置いて待ち続ける (`IORING_RECV_MULTISHOT`)。
    pub repeating: bool,
}

/// 送受信の欄を確かめる。
const fn transfer(entry: &Entry, sending: Sending) -> Result<Operation, Unprepared> {
    let flags = entry.priority;
    let allowed = if sending.receives() { POLL_FIRST | MULTISHOT | FIXED_BUFFER } else { POLL_FIRST };
    if flags & !allowed != 0 {
        return Err(Unprepared::Invalid);
    }
    let selects = entry.flags & SELECT != 0;
    // (繰り返す受け取りは組から選び、長さは指さず、全てを待たない)
    let repeating = flags & MULTISHOT != 0;
    let messages = matches!(sending, Sending::ReceiveMessage);
    if repeating && (!selects || entry.operation_flags & WAIT_ALL != 0 || (!messages && entry.length != 0)) {
        return Err(Unprepared::Invalid);
    }
    if flags & FIXED_BUFFER != 0 {
        return Err(Unprepared::Unheld);
    }
    // (送る向きは MSG_NOSIGNAL を足すので、SIGPIPE は送られない)
    let message_flags = if sending.receives() { entry.operation_flags } else { entry.operation_flags | NO_SIGNAL };
    let manner = Manner { poll_first: flags & POLL_FIRST != 0, dont_wait: message_flags & DONT_WAIT != 0, wait_all: message_flags & WAIT_ALL != 0, repeating };
    let choice = if selects { Choice::Group(entry.buffer_index) } else { Choice::Address };
    Ok(Operation::Message { sending, descriptor: entry.descriptor, address: entry.address, length: entry.length, flags: message_flags, manner, choice })
}

/// send の欄を確かめる。`addr2` は番地、`addr_len` はその長さで、続く 2 バイトは 0。
pub(super) const fn send(entry: &Entry) -> Result<Operation, Unprepared> {
    let [a, b, c, d] = entry.file_index.to_le_bytes();
    if c != 0 || d != 0 {
        return Err(Unprepared::Invalid);
    }
    transfer(entry, Sending::Send { to: entry.offset, to_length: u16::from_le_bytes([a, b]) })
}

/// recv の欄を確かめる。
pub(super) const fn receive(entry: &Entry) -> Result<Operation, Unprepared> {
    if entry.file_index != 0 || entry.offset != 0 {
        return Err(Unprepared::Invalid);
    }
    transfer(entry, Sending::Receive)
}

/// sendmsg と recvmsg の欄を確かめる。
pub(super) const fn message(entry: &Entry, sending: Sending) -> Result<Operation, Unprepared> {
    if entry.file_index != 0 || entry.offset != 0 {
        return Err(Unprepared::Invalid);
    }
    transfer(entry, sending)
}

/// accept の欄を確かめる。
pub(super) const fn accept(entry: &Entry) -> Result<Operation, Unprepared> {
    if entry.length != 0 || entry.buffer_index != 0 || entry.priority & !ACCEPT_MULTISHOT != 0 {
        return Err(Unprepared::Invalid);
    }
    let flags = entry.operation_flags;
    let repeating = entry.priority & ACCEPT_MULTISHOT != 0;
    // (繰り返し受け付けて登録した枠に開くのは、空きを選ぶ指定だけ)
    if repeating && entry.file_index != 0 && entry.file_index != u32::MAX {
        return Err(Unprepared::Invalid);
    }
    // (登録した枠に開く指定は、CLOEXEC と一緒には使えない)
    if entry.file_index != 0 && flags & CLOSE_ON_EXEC != 0 {
        return Err(Unprepared::Invalid);
    }
    if flags & !(CLOSE_ON_EXEC | NONBLOCK) != 0 {
        return Err(Unprepared::Invalid);
    }
    Ok(Operation::Accept { descriptor: entry.descriptor, at: entry.address, size: entry.offset, flags, repeating, into: Destination::named(entry.file_index) })
}

/// connect の欄を確かめる。番地の長さは `addr2` の下の 32 ビット。
pub(super) const fn connect(entry: &Entry) -> Result<Operation, Unprepared> {
    if entry.priority != 0 || entry.length != 0 || entry.buffer_index != 0 || entry.operation_flags != 0 || entry.file_index != 0 {
        return Err(Unprepared::Invalid);
    }
    let [a, b, c, d, ..] = entry.offset.to_le_bytes();
    Ok(Operation::Connect { descriptor: entry.descriptor, at: entry.address, length: u32::from_le_bytes([a, b, c, d]) })
}

/// socket の欄を確かめる。領域は記述子の欄、種類は位置の欄の下の 32 ビット、取り決めは長さの欄。
pub(super) const fn socket(entry: &Entry) -> Result<Operation, Unprepared> {
    if entry.priority != 0 || entry.address != 0 || entry.buffer_index != 0 || entry.operation_flags != 0 {
        return Err(Unprepared::Invalid);
    }
    let [a, b, c, d, ..] = entry.offset.to_le_bytes();
    let kind = u32::from_le_bytes([a, b, c, d]);
    let flags = kind & !TYPE_MASK;
    if flags & !(CLOSE_ON_EXEC | NONBLOCK) != 0 || (entry.file_index != 0 && flags & CLOSE_ON_EXEC != 0) {
        return Err(Unprepared::Invalid);
    }
    Ok(Operation::Socket { domain: entry.descriptor.cast_unsigned(), kind, protocol: entry.length, into: Destination::named(entry.file_index) })
}

/// shutdown の欄を確かめる。
pub(super) const fn shutdown(entry: &Entry) -> Result<Operation, Unprepared> {
    if entry.priority != 0 || entry.offset != 0 || entry.address != 0 || entry.operation_flags != 0 || entry.buffer_index != 0 || entry.file_index != 0 {
        return Err(Unprepared::Invalid);
    }
    Ok(Operation::Shutdown { descriptor: entry.descriptor, how: entry.length })
}
