//! 使えるのを待つ要求 (`IORING_OP_POLL_ADD`)、その取り消しと付け直し、取り消し (`IORING_OP_ASYNC_CANCEL`)。

use super::completion::Completion;
use super::entry::{Entry, SKIP};
use super::operation::{Operation, Unprepared};
use crate::errno::Errno;

/// `IORING_OP_POLL_ADD`。
pub(super) const ADD: u8 = 6;
/// `IORING_OP_POLL_REMOVE`。
pub(super) const REMOVE: u8 = 7;
/// `IORING_OP_ASYNC_CANCEL`。
pub(super) const CANCEL: u8 = 14;
/// `IORING_POLL_ADD_MULTI`。
const MULTI: u32 = 1;
/// `IORING_POLL_UPDATE_EVENTS`。
const UPDATE_EVENTS: u32 = 1 << 1;
/// `IORING_POLL_UPDATE_USER_DATA`。
const UPDATE_USER_DATA: u32 = 1 << 2;
/// `IORING_ASYNC_CANCEL_ALL`。
const ALL: u32 = 1;
/// `IORING_ASYNC_CANCEL_FD`。
const BY_DESCRIPTOR: u32 = 1 << 1;
/// `IORING_ASYNC_CANCEL_ANY`。
const ANY: u32 = 1 << 2;
/// `IORING_ASYNC_CANCEL_FD_FIXED`。
const FIXED_DESCRIPTOR: u32 = 1 << 3;
/// `IORING_ASYNC_CANCEL_USERDATA`。
const BY_USER_DATA: u32 = 1 << 4;
/// `IORING_ASYNC_CANCEL_OP`。
const BY_OPERATION: u32 = 1 << 5;

/// 付け直す中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Repoll {
    /// 新しく待つこと。
    pub events: Option<u16>,
    /// 新しい `user_data`。
    pub user_data: Option<u64>,
}

/// どれを取り消すか。`None` の欄は問わない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Criteria {
    /// 要求の `user_data`。
    pub user_data: Option<u64>,
    /// 要求の記述子の指すもの。
    pub descriptor: Option<i32>,
    /// 要求の操作。
    pub opcode: Option<u8>,
    /// 当てはまる全てを取り消し、数を答える。
    pub all: bool,
    /// `descriptor` は登録した記述子の枠。
    pub fixed: bool,
}

/// 待つことの欄を確かめる。
pub(super) const fn add(entry: &Entry) -> Result<Operation, Unprepared> {
    if entry.buffer_index != 0 || entry.file_index != 0 || entry.offset != 0 || entry.address != 0 || entry.length & !MULTI != 0 {
        return Err(Unprepared::Invalid);
    }
    let repeating = entry.length & MULTI != 0;
    if repeating && entry.flags & SKIP != 0 {
        return Err(Unprepared::Invalid);
    }
    let [a, b, ..] = entry.operation_flags.to_le_bytes();
    Ok(Operation::Poll { descriptor: entry.descriptor, events: u16::from_le_bytes([a, b]), repeating })
}

/// 待つのを取り消すか付け直す欄を確かめる。
pub(super) const fn remove(entry: &Entry) -> Result<Operation, Unprepared> {
    let flags = entry.length;
    if entry.buffer_index != 0 || entry.file_index != 0 || flags & !(MULTI | UPDATE_EVENTS | UPDATE_USER_DATA) != 0 || flags == MULTI {
        return Err(Unprepared::Invalid);
    }
    if flags & UPDATE_USER_DATA == 0 && entry.offset != 0 {
        return Err(Unprepared::Invalid);
    }
    if flags & UPDATE_EVENTS == 0 && entry.operation_flags != 0 {
        return Err(Unprepared::Invalid);
    }
    // (付け直しは、一度だけ答えるか何度も答えるかを変えないので、`MULTI` は読むだけ)
    let [a, b, ..] = entry.operation_flags.to_le_bytes();
    let events = if flags & UPDATE_EVENTS != 0 { Some(u16::from_le_bytes([a, b])) } else { None };
    let user_data = if flags & UPDATE_USER_DATA != 0 { Some(entry.offset) } else { None };
    let update = if flags == 0 { None } else { Some(Repoll { events, user_data }) };
    Ok(Operation::PollRemove { target: entry.address, update })
}

/// 取り消しの欄を確かめる。`marked` は要求の `IOSQE_FIXED_FILE` で、記述子を登録した表の枠にする。
pub(super) const fn cancel(entry: &Entry, marked: bool) -> Result<Operation, Unprepared> {
    let flags = entry.operation_flags;
    if entry.offset != 0 || entry.file_index != 0 || flags & !(ALL | BY_DESCRIPTOR | ANY | FIXED_DESCRIPTOR | BY_USER_DATA | BY_OPERATION) != 0 {
        return Err(Unprepared::Invalid);
    }
    if flags & ANY != 0 && flags & (BY_DESCRIPTOR | BY_OPERATION) != 0 {
        return Err(Unprepared::Invalid);
    }
    // (何も指さなければ `user_data` で探し、記述子か操作を指せば、指したときだけ `user_data` も見る)
    let by_data = flags & ANY == 0 && (flags & (BY_DESCRIPTOR | BY_OPERATION) == 0 || flags & BY_USER_DATA != 0);
    let [opcode, ..] = entry.length.to_le_bytes();
    Ok(Operation::Cancel(Criteria {
        user_data: if by_data { Some(entry.address) } else { None },
        descriptor: if flags & BY_DESCRIPTOR != 0 { Some(entry.descriptor) } else { None },
        opcode: if flags & BY_OPERATION != 0 { Some(opcode) } else { None },
        all: flags & (ALL | ANY) != 0,
        fixed: marked || flags & FIXED_DESCRIPTOR != 0,
    }))
}

/// 使えるようになったら行う操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Then {
    /// 行うこと。
    pub operation: Operation,
    /// 待つ前に移し終えた長さ。
    pub done: u32,
}

/// 使えるのを待っている要求。`then` が無ければ `IORING_OP_POLL_ADD` で、あれば使えるようになって行う操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Poll {
    /// 答えに付ける値。
    pub user_data: u64,
    /// 待つこと (`POLL*`)。
    pub events: u16,
    /// 待つ開いたものの番号。
    pub description: u64,
    /// 開いたものを持っているか (自分の輪を待つ要求は持たない)。
    pub held: bool,
    /// 成功の答えを置かない。
    pub quiet: bool,
    /// 終われば先へ進む鎖の番号。
    pub chain: Option<u64>,
    /// 出したスレッド。
    pub thread: u32,
    /// 出したスレッドは終わった。起こされると取り消される。
    pub orphaned: bool,
    /// 使えるようになったら行う操作。
    pub then: Option<Then>,
    /// 起こされるたびに答える要求の、起こされ方。
    pub repeating: Option<Repeating>,
}

/// 何度も答える待ちの、起こされ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Repeating {
    /// 起こされたことを知るための番号。
    pub serial: i32,
    /// 待つのは輪。Linux は、答えを置いたことで輪に起こされた要求を、その一度の答えで終える (`EPOLL_URING_WAKE`)。
    pub of_ring: bool,
}

/// 待つ開いたものの、調べた様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Woke {
    /// 待つことのうち、今起きていること。
    pub events: u16,
    /// 起こされて調べた (受け付けたときに調べたのではない)。
    pub stirred: bool,
}

impl Poll {
    /// 要求の `IORING_OP_*`。
    #[must_use]
    pub const fn opcode(&self) -> u8 {
        match self.then {
            Some(then) => then.operation.opcode(),
            None => ADD,
        }
    }

    /// 起きて答えた後も待ち続けるか。`room` は取っておかずに置ける答えの数で、`stirred` は起こされて調べたこと。
    pub(super) const fn repeats(&self, room: u32, stirred: bool) -> bool {
        match self.repeating {
            Some(repeating) => room > 0 && !(repeating.of_ring && stirred),
            None => false,
        }
    }

    /// 取り消した答え。移し終えた分があれば、その長さ。
    #[must_use]
    pub const fn canceled(self) -> Completion {
        let result = match self.then {
            Some(Then { done: done @ 1.., .. }) => done.cast_signed(),
            Some(_) | None => Errno::Canceled.number().cast_signed().wrapping_neg(),
        };
        Completion { user_data: self.user_data, result, flags: match self.then { Some(then) => then.operation.held_flags(), None => 0 }, chain: self.chain, hidden: false }
    }
}
