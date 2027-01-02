//! 記述子に触れる操作の、受け付けるときの欄の確かめ。行うのは OS の層。

use super::slots::{Closing, Destination};
use super::naming::NameChange;
use super::naming;
use super::entry::{Entry, SELECT};
use super::transfer::{Buffer, Direction, Offset, TransferFlags, transfer};
use super::network::{self, Choice, Manner, Sending};
use super::provided::{self, Change};
use super::poll::{self, Criteria, Repoll};
use super::open;
use super::timeout::{self, LinkRequest, TimeoutRequest, Update};
use crate::errno::Errno;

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
        /// 閉じるもの。
        target: Closing,
    },
    /// openat。名前は受け付けで読む。
    Open {
        /// 名前をたどり始める記述子。
        directory: i32,
        /// 名前の番地。
        address: u64,
        /// `O_*`。
        flags: u32,
        /// 作るときの権限。
        mode: u32,
        /// 記述子でなく置く枠。
        into: Option<Destination>,
    },
    /// statx。名前は受け付けで読む。
    Stat {
        /// 名前をたどり始める記述子。
        directory: i32,
        /// 名前の番地。
        address: u64,
        /// `AT_*`。
        flags: u32,
        /// `STATX_*`。
        mask: u32,
        /// 状態を書く番地。
        answer: u64,
    },
    /// epoll_ctl。`struct epoll_event` は受け付けで読む。
    EpollControl {
        /// epoll の記述子。
        epoll: i32,
        /// `EPOLL_CTL_*`。
        operation: u32,
        /// 見張る記述子。
        descriptor: i32,
        /// `struct epoll_event` の番地。
        address: u64,
    },
    /// 名前を作り、消し、替える。名前は受け付けで読む。
    Names(NameChange),
    /// 時間切れ。
    Timeout(TimeoutRequest),
    /// 連結の時間切れ。受け付けで直前の要求の見張りになり、単独では行わない。
    LinkTimeout(LinkRequest),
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
        /// 起こされるたびに答える (`IORING_POLL_ADD_MULTI`)。
        repeating: bool,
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
        /// バッファの指し方。
        choice: Choice,
    },
    /// `PROVIDE_BUFFERS` と `REMOVE_BUFFERS`。
    Buffers(Change),
    /// accept4。
    Accept {
        /// 接続のたびに答えを置いて待ち続ける (`IORING_ACCEPT_MULTISHOT`)。
        repeating: bool,
        /// 待ち受ける記述子。
        descriptor: i32,
        /// 相手の番地を書く番地。
        at: u64,
        /// その長さの番地。
        size: u64,
        /// `SOCK_*`。
        flags: u32,
        /// 記述子でなく置く枠。
        into: Option<Destination>,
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
            Operation::Transfer { direction: Direction::Read, buffer: Buffer::One { .. } | Buffer::Selected { vector: false, .. }, .. } => READ,
            Operation::Transfer { direction: Direction::Write, buffer: Buffer::One { .. } | Buffer::Selected { vector: false, .. }, .. } => WRITE,
            Operation::Transfer { direction: Direction::Read, buffer: Buffer::Vector { .. } | Buffer::Selected { vector: true, .. } | Buffer::Listed { .. }, .. } => READ_VECTOR,
            Operation::Transfer { direction: Direction::Write, buffer: Buffer::Vector { .. } | Buffer::Selected { vector: true, .. } | Buffer::Listed { .. }, .. } => WRITE_VECTOR,
            Operation::Sync { .. } => SYNC,
            Operation::Close { .. } => CLOSE,
            Operation::Open { .. } => open::OPEN,
            Operation::Stat { .. } => open::STATUS,
            Operation::EpollControl { .. } => open::CONTROL,
            Operation::Names(change) => change.opcode(),
            Operation::Timeout(_) => timeout::TIMEOUT,
            Operation::TimeoutRemove { .. } => timeout::REMOVE,
            Operation::LinkTimeout(_) => timeout::LINK_TIMEOUT,
            Operation::Poll { .. } => poll::ADD,
            Operation::PollRemove { .. } => poll::REMOVE,
            Operation::Cancel(_) => poll::CANCEL,
            Operation::Message { sending: Sending::Send { .. }, .. } => network::SEND,
            Operation::Message { sending: Sending::Receive, .. } => network::RECEIVE,
            Operation::Message { sending: Sending::SendMessage, .. } => network::SEND_MESSAGE,
            Operation::Message { sending: Sending::ReceiveMessage | Sending::ReceiveFramed(_), .. } => network::RECEIVE_MESSAGE,
            Operation::Buffers(Change::Provide(_)) => provided::PROVIDE,
            Operation::Buffers(Change::Remove { .. }) => provided::REMOVE,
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
            Operation::Close { .. } | Operation::Open { .. } | Operation::Stat { .. } | Operation::EpollControl { .. } | Operation::Names(_) | Operation::Timeout(_) | Operation::LinkTimeout(_) | Operation::TimeoutRemove { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) | Operation::Buffers(_) => false,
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
    /// この誤りで受け付けない。
    Refused(Errno),
}



/// 記述子に触れる要求 `entry` の欄を確かめる。`fixed` は `IOSQE_FIXED_FILE`。持たない操作は `Unheld`。
pub(super) fn prepare(entry: &Entry, fixed: bool) -> Result<Operation, Unprepared> {
    let one = Buffer::One { address: entry.address, length: entry.length };
    let vector = Buffer::Vector { address: entry.address, count: entry.length };
    match entry.opcode {
        READ_FIXED => transfer(entry, Direction::Read, Buffer::Fixed { address: entry.address, length: entry.length, index: entry.buffer_index }),
        WRITE_FIXED => transfer(entry, Direction::Write, Buffer::Fixed { address: entry.address, length: entry.length, index: entry.buffer_index }),
        READ if entry.flags & SELECT != 0 => transfer(entry, Direction::Read, Buffer::Selected { group: entry.buffer_index, length: entry.length, vector: false }),
        READ => transfer(entry, Direction::Read, one),
        WRITE => transfer(entry, Direction::Write, one),
        // (組から選ぶ readv の並びは一つだけ)
        READ_VECTOR if entry.flags & SELECT != 0 && entry.length != 1 => Err(Unprepared::Invalid),
        READ_VECTOR if entry.flags & SELECT != 0 => transfer(entry, Direction::Read, Buffer::Listed { group: entry.buffer_index, address: entry.address }),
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
            let Some(slot) = entry.file_index.checked_sub(1) else { return Ok(Operation::Close { target: Closing::Descriptor(entry.descriptor) }) };
            if entry.descriptor != 0 {
                return Err(Unprepared::Invalid);
            }
            Ok(Operation::Close { target: Closing::Slot(slot) })
        }
        provided::PROVIDE => provided::provide(entry),
        open::OPEN => open::open(entry, fixed),
        open::STATUS => open::status(entry, fixed),
        open::CONTROL => open::control(entry),
        naming::RENAME | naming::UNLINK | naming::DIRECTORY | naming::SYMLINK | naming::LINK => naming::prepare(entry, fixed),
        provided::REMOVE => provided::removal(entry),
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
        timeout::LINK_TIMEOUT => timeout::linked(entry),
        _ => Err(Unprepared::Unheld),
    }
}
