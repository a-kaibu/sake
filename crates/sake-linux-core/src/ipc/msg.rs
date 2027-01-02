//! System V の伝文の列 (`msgget`・`msgsnd`・`msgrcv`)。

use std::collections::VecDeque;

use crate::errno::Errno;

mod control;
mod queues;
#[cfg(test)]
mod tests;

pub use self::control::{Command, Settings, Way, settings, size, state};
pub use self::queues::{Queues, Receiving, Sender, Sending, Sent};

/// 列の数の上限 (`/proc/sys/kernel/msgmni`)。
pub const MOST_QUEUES: u32 = 32_000;
/// 伝文一つの長さの上限 (`msgmax`)。
pub const LARGEST: usize = 8192;
/// 列の持てる長さの始めの値 (`msgmnb`)。
pub const CAPACITY: u64 = 16_384;

/// 伝文一つの長さと番号を確かめる前の、`msgsnd` の引数。
///
/// # 契約
/// - 拒む: 番号が負か、長さが上限を超えるか、型が正でなければ EINVAL
/// - 後: 長さ @test(sake-linux-core ipc::msg::tests::messages_are_checked_before_sending)
pub fn sendable(queue: u32, length: u64, kind: i64) -> Result<usize, Errno> {
    match usize::try_from(length) {
        Ok(length) if queue.cast_signed() >= 0 && length <= LARGEST && kind >= 1 => Ok(length),
        Ok(_) | Err(_) => Err(Errno::Invalid),
    }
}

/// 伝文一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    /// 型 (正の数)。
    pub kind: i64,
    /// 内容。
    pub text: Vec<u8>,
}

/// 最後に扱ったプロセスと時刻 (秒)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Last {
    /// プロセス。
    pub process: u32,
    /// 時刻。
    pub time: u64,
}

/// 列一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Queue {
    pub(in crate::ipc) messages: VecDeque<Message>,
    pub(in crate::ipc) bytes: u64,
    /// 持てる長さ (`msg_qbytes`)。
    pub capacity: u64,
    /// 最後の送り。
    pub sent: Last,
    /// 最後の受け取り。
    pub received: Last,
    /// 作ったか設定を替えた時刻。
    pub changed: u64,
}

/// どの伝文を受け取るか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    /// 先頭 (`msgtyp` が 0)。
    Any,
    /// その型の先頭。
    Of(i64),
    /// その型でない先頭 (`MSG_EXCEPT`)。
    Except(i64),
    /// その値以下で、最も小さい型の先頭 (`msgtyp` が負)。
    AtMost(i64),
    /// 前からの番号のものを写す (`MSG_COPY`)。
    Copy(i64),
}

impl Selection {
    /// 型 `kind` の伝文を受け取る待ち手か。写す受け手は待たない。
    ///
    /// # 契約
    /// - 後: 受け取るなら真 @test(sake-linux-core ipc::msg::tests::selections_follow_the_type)
    #[must_use]
    pub const fn takes(self, kind: i64) -> bool {
        match self {
            Selection::Any => true,
            Selection::Of(wanted) => kind == wanted,
            Selection::Except(unwanted) => kind != unwanted,
            Selection::AtMost(most) => kind <= most,
            Selection::Copy(_) => false,
        }
    }

    /// `msgrcv` の型と旗からの選び方。
    ///
    /// # 契約
    /// - 拒む: `MSG_COPY` に `IPC_NOWAIT` が無いか `MSG_EXCEPT` があれば EINVAL
    /// - 後: 0 は先頭、正はその型、負は絶対値以下の最小 @test(sake-linux-core ipc::msg::tests::selections_follow_the_type)
    pub const fn requested(kind: i64, flags: u32) -> Result<Selection, Errno> {
        if flags & MSG_COPY != 0 {
            return if flags & NOWAIT == 0 || flags & MSG_EXCEPT != 0 { Err(Errno::Invalid) } else { Ok(Selection::Copy(kind)) };
        }
        Ok(match kind {
            0 => Selection::Any,
            kind if kind < 0 => Selection::AtMost(kind.saturating_neg()),
            kind if flags & MSG_EXCEPT != 0 => Selection::Except(kind),
            kind => Selection::Of(kind),
        })
    }
}

/// `msgsnd`・`msgrcv` の旗の、待たない印 (`IPC_NOWAIT`)。
pub const NOWAIT: u32 = 0o4000;
/// 長すぎる伝文を切り詰める (`MSG_NOERROR`)。
pub const TRUNCATE: u32 = 0o10000;
/// `MSG_EXCEPT`。
const MSG_EXCEPT: u32 = 0o20000;
/// `MSG_COPY`。
const MSG_COPY: u32 = 0o40000;

impl Queue {
    /// 時刻 `now` に作った空の列。
    #[must_use]
    pub const fn new(now: u64) -> Queue {
        Queue { messages: VecDeque::new(), bytes: 0, capacity: CAPACITY, sent: Last { process: 0, time: 0 }, received: Last { process: 0, time: 0 }, changed: now }
    }

    /// 伝文の数。
    #[must_use]
    pub fn count(&self) -> usize {
        self.messages.len()
    }

    /// 伝文の内容の長さの合計。
    #[must_use]
    pub const fn bytes(&self) -> u64 {
        self.bytes
    }

    /// 長さ `len` の伝文を足せるか。数も長さの合計も、持てる長さを超えない。
    ///
    /// # 契約
    /// - 後: 足せれば真 @test(sake-linux-core ipc::msg::tests::a_queue_holds_up_to_its_capacity)
    #[must_use]
    pub fn fits(&self, len: usize) -> bool {
        self.bytes.saturating_add(sake_num::len64(len)) <= self.capacity && sake_num::len64(self.messages.len()) < self.capacity
    }

    /// 伝文を末尾に足す。
    ///
    /// # 契約
    /// - 前: [`Queue::fits`] @caller
    /// - 後: 数と長さが増え、最後の送りは `by` @test(sake-linux-core ipc::msg::tests::a_queue_holds_up_to_its_capacity)
    pub fn send(&mut self, message: Message, by: Last) {
        self.bytes = self.bytes.saturating_add(sake_num::len64(message.text.len()));
        self.messages.push_back(message);
        self.sent = by;
    }

    /// `selection` の選ぶ伝文の場所。
    fn chosen(&self, selection: Selection) -> Option<usize> {
        match selection {
            Selection::Any => (!self.messages.is_empty()).then_some(0),
            Selection::Of(kind) => self.messages.iter().position(|message| message.kind == kind),
            Selection::Except(kind) => self.messages.iter().position(|message| message.kind != kind),
            Selection::AtMost(most) => {
                let mut best: Option<(usize, i64)> = None;
                for (at, message) in self.messages.iter().enumerate() {
                    if message.kind <= most && best.is_none_or(|(_, kind)| message.kind < kind) {
                        best = Some((at, message.kind));
                    }
                }
                best.map(|(at, _)| at)
            }
            Selection::Copy(at) => usize::try_from(at).ok().filter(|&at| at < self.messages.len()),
        }
    }

    /// `selection` の選ぶ伝文を、`room` バイトまで受け取る。写す (`MSG_COPY`) なら残す。
    ///
    /// # 契約
    /// - 拒む: `room` に入らず `truncate` でなければ E2BIG で、何も変えない
    /// - 後: 無ければ `None`。受け取れば数と長さが減り、最後の受け取りは `by` @test(sake-linux-core ipc::msg::tests::selections_follow_the_type)
    pub fn receive(&mut self, selection: Selection, room: usize, truncate: bool, by: Last) -> Result<Option<Message>, Errno> {
        let Some(at) = self.chosen(selection) else { return Ok(None) };
        let Some(message) = self.messages.get(at) else { return Ok(None) };
        if message.text.len() > room && !truncate {
            return Err(Errno::ArgumentsTooLong);
        }
        let mut message = if matches!(selection, Selection::Copy(_)) {
            message.clone()
        } else {
            let Some(taken) = self.messages.remove(at) else { return Ok(None) };
            self.bytes = self.bytes.saturating_sub(sake_num::len64(taken.text.len()));
            self.received = by;
            taken
        };
        message.text.truncate(room);
        Ok(Some(message))
    }
}
