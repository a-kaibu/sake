//! 使えるのを待つ要求 (`IORING_OP_POLL_ADD`)、その取り消しと付け直し、取り消し (`IORING_OP_ASYNC_CANCEL`)。

use super::completion::Completion;
use super::entry::Entry;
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
    if entry.length & MULTI != 0 {
        return Err(Unprepared::Unheld);
    }
    let [a, b, ..] = entry.operation_flags.to_le_bytes();
    Ok(Operation::Poll { descriptor: entry.descriptor, events: u16::from_le_bytes([a, b]) })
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
    if flags & MULTI != 0 {
        return Err(Unprepared::Unheld);
    }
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

    /// 取り消した答え。移し終えた分があれば、その長さ。
    #[must_use]
    pub const fn canceled(self) -> Completion {
        let result = match self.then {
            Some(Then { done: done @ 1.., .. }) => done.cast_signed(),
            Some(_) | None => Errno::Canceled.number().cast_signed().wrapping_neg(),
        };
        Completion { user_data: self.user_data, result, flags: 0, chain: self.chain, hidden: false }
    }
}

/// 一つの輪の、使えるのを待っている要求。出した順に持つ。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Polls(Vec<Poll>);

impl Polls {
    /// 要求を足す。
    pub fn arm(&mut self, poll: Poll) {
        self.0.push(poll);
    }

    /// 待っているものが無いか。
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// 待っているもの。新しい順 (起こされる順)。
    pub fn newest_first(&self) -> impl Iterator<Item = &Poll> {
        self.0.iter().rev()
    }

    /// `wanted` に当てはまる最も新しいものを取り出す。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: 取り出したものは待たない @test(sake-linux-core uring::tests::polling::polls_are_taken_newest_first)
    pub fn take(&mut self, wanted: impl Fn(&Poll) -> bool) -> Option<Poll> {
        let at = self.0.iter().rposition(wanted)?;
        Some(self.0.remove(at))
    }

    /// 出したスレッドが `alive` でない要求に、終わった印を付ける。Linux と同じく、起こされるまでは残る。
    ///
    /// # 契約
    /// - 後: 印の無い要求のスレッドは全て `alive` @test(sake-linux-core uring::tests::polling::polls_are_taken_newest_first)
    pub fn orphan(&mut self, alive: impl Fn(u32) -> bool) {
        for poll in &mut self.0 {
            poll.orphaned |= !alive(poll.thread);
        }
    }

    /// 要求を入れ替える (移し終えた長さを覚える)。並びは変えない。
    pub fn advance(&mut self, at: &Poll, done: u32) {
        if let Some(poll) = self.0.iter_mut().find(|poll| *poll == at)
            && let Some(then) = &mut poll.then
        {
            then.done = done;
        }
    }

    /// `ready` に尋ね、起きたことのある要求を取り出して、置く答えにする。終わったスレッドの要求は、操作を残していても
    /// 取り消した答えになる (古い順)。他は新しい順。
    ///
    /// # 契約
    /// - 拒む: `ready` の失敗
    /// - 後: 起きたことが 0 でないものは待たない。答えはその旗か取り消し。起きただけの `quiet` のものは置かない。
    ///   取り出したものの全て @test(sake-linux-core uring::tests::polling::polls_are_taken_newest_first)
    pub fn fire<E>(&mut self, mut ready: impl FnMut(&Poll) -> Result<u16, E>) -> Result<Vec<(Poll, Option<Completion>)>, E> {
        let mut fired = Vec::new();
        let mut at = 0;
        while let Some(poll) = self.0.get(at) {
            if poll.orphaned && ready(poll)? != 0 {
                let poll = self.0.remove(at);
                fired.push((poll, Some(poll.canceled())));
            } else {
                at = at.saturating_add(1);
            }
        }
        let mut at = self.0.len();
        while let Some(before) = at.checked_sub(1) {
            at = before;
            // (後で操作を行う要求は、行う側が取り出す)
            let Some(poll) = self.0.get(at).filter(|poll| !poll.orphaned && poll.then.is_none()) else { continue };
            let happened = ready(poll)?;
            if happened != 0 {
                let poll = self.0.remove(at);
                let answer = Completion { user_data: poll.user_data, result: happened.into(), flags: 0, chain: poll.chain, hidden: poll.quiet };
                fired.push((poll, (!poll.quiet || poll.chain.is_some()).then_some(answer)));
            }
        }
        Ok(fired)
    }
}
