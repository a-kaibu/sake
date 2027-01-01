//! 記述子に触れる操作の、受け付けるときの欄の確かめ。行うのは OS の層。

use super::entry::Entry;
use super::network::{self, Manner, Sending};
use super::poll::{self, Criteria, Repoll};
use super::timeout::{self, TimeoutRequest, Update};

/// `IORING_OP_READV`。
pub(super) const READ_VECTOR: u8 = 1;
/// `IORING_OP_READ_FIXED`。
pub(super) const READ_FIXED: u8 = 4;
/// `IORING_OP_WRITE_FIXED`。
pub(super) const WRITE_FIXED: u8 = 5;
/// `IORING_OP_WRITEV`。
pub(super) const WRITE_VECTOR: u8 = 2;
/// `IORING_OP_FSYNC`。
pub(super) const SYNC: u8 = 3;
/// `IORING_OP_CLOSE`。
pub(super) const CLOSE: u8 = 19;
/// `IORING_OP_READ`。
pub(super) const READ: u8 = 22;
/// `IORING_OP_WRITE`。
pub(super) const WRITE: u8 = 23;
/// `IORING_FSYNC_DATASYNC`。
const DATA_ONLY: u32 = 1;
/// 6.8 の知る `RWF_*` (HIPRI・DSYNC・SYNC・NOWAIT・APPEND)。
const TRANSFER_FLAGS: u32 = 0x1F;

/// 読むか書くか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// ゲストのメモリへ読む。
    Read,
    /// ゲストのメモリから書く。
    Write,
}

/// 読み書きする位置の欄。位置を持たないもの (パイプ・ソケット・端末) では、0 以上の値を使わない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offset {
    /// -1: 今の位置を使い、進める。
    Current,
    /// 指した位置。今の位置は変わらない。
    At(i64),
    /// -1 でない負の数。位置の無いものでも EINVAL。
    Negative,
}

/// ゲストのメモリの指し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Buffer {
    /// 一つの範囲。
    One {
        /// 番地。
        address: u64,
        /// 長さ。
        length: u32,
    },
    /// `struct iovec` の並び。
    Vector {
        /// 並びの番地。
        address: u64,
        /// 並びの個数。
        count: u32,
    },
    /// 登録したバッファの中の範囲 (`READ_FIXED`・`WRITE_FIXED`)。
    Fixed {
        /// 番地。
        address: u64,
        /// 長さ。
        length: u32,
        /// 登録した表の枠。
        index: u16,
    },
    /// 固定したページの中の範囲。`pin` が `None` なら、範囲はバッファに収まらない (EFAULT)。
    Pinned {
        /// 固定の番号。
        pin: Option<u64>,
        /// 固定したページの先頭からの位置。
        offset: u64,
        /// 長さ。
        length: u32,
    },
}

/// 読み書きの旗 (`RWF_*`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferFlags {
    /// 旗は無い。
    None,
    /// 6.8 の知らない旗がある。記述子の確かめの後で EOPNOTSUPP。
    Unknown,
}

/// 記述子に触れる操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    /// read・readv・write・writev。
    Transfer {
        /// 読むか書くか。
        direction: Direction,
        /// 記述子。
        descriptor: i32,
        /// 位置。
        offset: Offset,
        /// ゲストのメモリ。
        buffer: Buffer,
        /// 旗。
        flags: TransferFlags,
    },
    /// fsync・fdatasync。
    Sync {
        /// 記述子。
        descriptor: i32,
        /// 範囲 (位置と長さ) の始まりが負でないか。負なら記述子の確かめの後で EINVAL。
        ranged: bool,
    },
    /// close。
    Close {
        /// 記述子。
        descriptor: i32,
    },
    /// 時間切れ。
    Timeout(TimeoutRequest),
    /// 時間切れの取り消しか付け直し。
    TimeoutRemove {
        /// 時間切れの要求の `user_data`。
        target: u64,
        /// 付け直す時刻。`None` なら取り消し。
        update: Option<Update>,
    },
    /// 使えるのを待つ。
    Poll {
        /// 記述子。
        descriptor: i32,
        /// 待つこと (`POLL*`)。
        events: u16,
    },
    /// 待つのを取り消すか付け直す。
    PollRemove {
        /// 待つ要求の `user_data`。
        target: u64,
        /// 付け直す中身。`None` なら取り消し。
        update: Option<Repoll>,
    },
    /// 取り消し。
    Cancel(Criteria),
    /// send・recv・sendmsg・recvmsg。
    Message {
        /// 送るか受けるか。
        sending: Sending,
        /// 記述子。
        descriptor: i32,
        /// 内容の番地 (`sendmsg` と `recvmsg` は `msghdr`)。
        address: u64,
        /// 内容の長さ。
        length: u32,
        /// `MSG_*`。
        flags: u32,
        /// 待ち方。
        manner: Manner,
    },
    /// accept4。
    Accept {
        /// 待ち受ける記述子。
        descriptor: i32,
        /// 相手の番地を書く番地。
        at: u64,
        /// その長さの番地。
        size: u64,
        /// `SOCK_*`。
        flags: u32,
    },
    /// connect。
    Connect {
        /// 記述子。
        descriptor: i32,
        /// 番地。
        at: u64,
        /// 番地の長さ。
        length: u32,
    },
    /// shutdown。
    Shutdown {
        /// 記述子。
        descriptor: i32,
        /// 向き。
        how: u32,
    },
}

impl Operation {
    /// `IORING_OP_*` の番号。
    #[must_use]
    pub(super) const fn opcode(&self) -> u8 {
        match self {
            Operation::Transfer { direction: Direction::Read, buffer: Buffer::Fixed { .. } | Buffer::Pinned { .. }, .. } => READ_FIXED,
            Operation::Transfer { direction: Direction::Write, buffer: Buffer::Fixed { .. } | Buffer::Pinned { .. }, .. } => WRITE_FIXED,
            Operation::Transfer { direction: Direction::Read, buffer: Buffer::One { .. }, .. } => READ,
            Operation::Transfer { direction: Direction::Write, buffer: Buffer::One { .. }, .. } => WRITE,
            Operation::Transfer { direction: Direction::Read, buffer: Buffer::Vector { .. }, .. } => READ_VECTOR,
            Operation::Transfer { direction: Direction::Write, buffer: Buffer::Vector { .. }, .. } => WRITE_VECTOR,
            Operation::Sync { .. } => SYNC,
            Operation::Close { .. } => CLOSE,
            Operation::Timeout(_) => timeout::TIMEOUT,
            Operation::TimeoutRemove { .. } => timeout::REMOVE,
            Operation::Poll { .. } => poll::ADD,
            Operation::PollRemove { .. } => poll::REMOVE,
            Operation::Cancel(_) => poll::CANCEL,
            Operation::Message { sending: Sending::Send { .. }, .. } => network::SEND,
            Operation::Message { sending: Sending::Receive, .. } => network::RECEIVE,
            Operation::Message { sending: Sending::SendMessage, .. } => network::SEND_MESSAGE,
            Operation::Message { sending: Sending::ReceiveMessage, .. } => network::RECEIVE_MESSAGE,
            Operation::Accept { .. } => network::ACCEPT,
            Operation::Connect { .. } => network::CONNECT,
            Operation::Shutdown { .. } => network::SHUTDOWN,
        }
    }

    /// 記述子の指すものに対して行うか (`IOSQE_FIXED_FILE` は登録した記述子を指す)。
    #[must_use]
    pub(super) const fn takes_file(&self) -> bool {
        match self {
            Operation::Transfer { .. } | Operation::Sync { .. } | Operation::Poll { .. } | Operation::Message { .. } | Operation::Accept { .. } | Operation::Connect { .. } | Operation::Shutdown { .. } => true,
            Operation::Close { .. } | Operation::Timeout(_) | Operation::TimeoutRemove { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) => false,
        }
    }
}

/// 欄の確かめで断る理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Unprepared {
    /// 使わない欄が 0 でないなど。EINVAL。
    Invalid,
    /// 登録した記述子を閉じる指定。EBADF。
    BadDescriptor,
    /// Linux は受け付けるが、sake の持たない指定。
    Unheld,
}

/// 読み書きの位置の欄。
const fn offset(field: u64) -> Offset {
    match field.cast_signed() {
        -1 => Offset::Current,
        at @ 0.. => Offset::At(at),
        _ => Offset::Negative,
    }
}

/// 読み書きの欄を確かめる。
const fn transfer(entry: &Entry, direction: Direction, buffer: Buffer) -> Result<Operation, Unprepared> {
    // (優先度は、種類 (上の 3 ビット) が無しで値があれば EINVAL。他の指定は sake が持たない)
    if entry.priority != 0 {
        return Err(if entry.priority >> 13 == 0 { Unprepared::Invalid } else { Unprepared::Unheld });
    }
    let flags = if entry.operation_flags == 0 {
        TransferFlags::None
    } else if entry.operation_flags & !TRANSFER_FLAGS != 0 {
        TransferFlags::Unknown
    } else {
        return Err(Unprepared::Unheld);
    };
    Ok(Operation::Transfer { direction, descriptor: entry.descriptor, offset: offset(entry.offset), buffer, flags })
}

/// 記述子に触れる要求 `entry` の欄を確かめる。`fixed` は `IOSQE_FIXED_FILE`。持たない操作は `Unheld`。
pub(super) const fn prepare(entry: &Entry, fixed: bool) -> Result<Operation, Unprepared> {
    let one = Buffer::One { address: entry.address, length: entry.length };
    let vector = Buffer::Vector { address: entry.address, count: entry.length };
    match entry.opcode {
        READ_FIXED => transfer(entry, Direction::Read, Buffer::Fixed { address: entry.address, length: entry.length, index: entry.buffer_index }),
        WRITE_FIXED => transfer(entry, Direction::Write, Buffer::Fixed { address: entry.address, length: entry.length, index: entry.buffer_index }),
        READ => transfer(entry, Direction::Read, one),
        WRITE => transfer(entry, Direction::Write, one),
        READ_VECTOR => transfer(entry, Direction::Read, vector),
        WRITE_VECTOR => transfer(entry, Direction::Write, vector),
        SYNC => {
            if entry.priority != 0 || entry.address != 0 || entry.buffer_index != 0 || entry.file_index != 0 || entry.operation_flags & !DATA_ONLY != 0 {
                return Err(Unprepared::Invalid);
            }
            Ok(Operation::Sync { descriptor: entry.descriptor, ranged: entry.offset.cast_signed() >= 0 })
        }
        CLOSE => {
            if entry.priority != 0 || entry.offset != 0 || entry.address != 0 || entry.length != 0 || entry.operation_flags != 0 || entry.buffer_index != 0 {
                return Err(Unprepared::Invalid);
            }
            if fixed {
                return Err(Unprepared::BadDescriptor);
            }
            // (登録した枠を閉じる指定は、記述子と一緒には使えない)
            if entry.file_index != 0 {
                return Err(Unprepared::Invalid);
            }
            Ok(Operation::Close { descriptor: entry.descriptor })
        }
        poll::ADD => poll::add(entry),
        poll::REMOVE => poll::remove(entry),
        poll::CANCEL => poll::cancel(entry, fixed),
        timeout::TIMEOUT => timeout::timeout(entry),
        network::SEND => network::send(entry),
        network::RECEIVE => network::receive(entry),
        network::SEND_MESSAGE => network::message(entry, Sending::SendMessage),
        network::RECEIVE_MESSAGE => network::message(entry, Sending::ReceiveMessage),
        network::ACCEPT => network::accept(entry),
        network::CONNECT => network::connect(entry),
        network::SHUTDOWN => network::shutdown(entry),
        timeout::REMOVE => timeout::removal(entry, fixed),
        _ => Err(Unprepared::Unheld),
    }
}
